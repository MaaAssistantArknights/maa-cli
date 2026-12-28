use std::{fs::File, sync::Arc, time::Duration};

use log::debug;
use maa_executor::{Device, Error as DeviceError, Executor};
use maa_run_types::{DeviceSpec, Outcome, Phase, RunEvent as Event, RunPlan, RunStatus, StopEnv};
use tokio::{
    select,
    sync::{mpsc, oneshot},
    time::{sleep, timeout},
};

use crate::{
    Error, Result, RunInfo, SubmittedRun,
    daemon::{SharedRuns, lock},
    resources::fingerprint,
    runs::Handle,
};

/// The time between two attempts to open a device that another program uses.
const RETRY: Duration = Duration::from_millis(if cfg!(test) { 50 } else { 1000 });

/// A run or direct operation in the queue of its device.
pub(crate) struct Job {
    pub spec: DeviceSpec,
    /// The locks of the files that [`spec`](Self::spec) refers to.
    pub locks: Vec<File>,
    pub action: Action,
}

pub(crate) enum Action {
    Run {
        plan: RunPlan,
        ticket: Ticket,
    },
    Screenshot(oneshot::Sender<Result<Vec<u8>>>),
    Click {
        x: i32,
        y: i32,
        reply: oneshot::Sender<Result<()>>,
    },
}

/// The way in which a run waits for its device.
pub(crate) enum Ticket {
    /// The run waits as long as necessary.
    Queued(Handle),
    /// The run only comes into being if the device can be opened immediately. Until then, the
    /// device is reserved.
    Immediate {
        info: RunInfo,
        /// The runs, if this one ends with its client.
        owner: Option<SharedRuns>,
        reply: oneshot::Sender<Result<SubmittedRun>>,
    },
}

/// The queue of a device, which executes one job after the other.
pub(crate) struct Queue {
    pub executor: Arc<Executor>,
    pub runs: SharedRuns,
    /// The time that a device is kept open without being used.
    pub idle_timeout: Duration,
    /// The device, if it is kept open since the last job.
    pub kept: Option<Open>,
}

/// A device that is kept open.
pub(crate) struct Open {
    device: Device,
    spec: DeviceSpec,
    /// The state of the resources before MaaCore has loaded them.
    resources: u64,
    /// They are the last field, so that they are unlocked last.
    _locks: Vec<File>,
}

impl Queue {
    /// Executes the jobs until no more can be sent, and closes the device.
    pub async fn serve(mut self, mut jobs: mpsc::UnboundedReceiver<Job>) {
        loop {
            let job = if self.kept.is_some() {
                timeout(self.idle_timeout, jobs.recv()).await
            } else {
                Ok(jobs.recv().await)
            };
            match job {
                Ok(Some(job)) => self.handle(job).await,
                Ok(None) => break,
                Err(_) => self.close().await,
            }
        }
        self.close().await;
    }

    async fn close(&mut self) {
        if let Some(open) = self.kept.take() {
            debug!("Closing the idle device");
            open.device.close().await;
        }
    }

    async fn handle(&mut self, job: Job) {
        let Job {
            spec,
            locks,
            action,
        } = job;
        let (plan, ticket) = match action {
            Action::Run { plan, ticket } => (plan, ticket),
            Action::Screenshot(reply) => {
                return self
                    .operate(spec, locks, reply, async |device| {
                        Ok(device.screenshot().await?.into_png())
                    })
                    .await;
            }
            Action::Click { x, y, reply } => {
                return self
                    .operate(spec, locks, reply, async |device| device.click(x, y).await)
                    .await;
            }
        };
        if let Ticket::Queued(run) = &ticket
            && run.is_cancelled()
        {
            return;
        }
        let goes_on = !plan.close_game && plan.environment.stop == StopEnv::Never;
        let resources = self.fingerprint(&spec, goes_on).await;
        let device = match self.reuse(&spec, resources).await {
            Some(device) => Ok(device),
            None => self.executor.open(spec.clone()),
        };
        let started = match ticket {
            Ticket::Queued(run) => self.wait(run, device, &spec).await,
            Ticket::Immediate { info, owner, reply } => self.start_now(info, owner, device, reply),
        };
        let Some((mut device, mut run)) = started else {
            return;
        };

        let status = execute(&mut device, plan, &mut run, &self.runs).await;
        // The device must be available as soon as the run is reported as finished.
        if goes_on {
            self.keep(Open {
                device,
                spec,
                resources,
                _locks: locks,
            })
            .await;
        } else {
            device.close().await;
        }
        let mut runs = lock(&self.runs);
        match status {
            Some(status) => runs.finish(run.id, status),
            None => {
                let error = Some(DeviceError::Interrupted.to_string());
                runs.abandon(run.id, Outcome::Failed, error);
            }
        }
    }

    async fn operate<T>(
        &mut self,
        spec: DeviceSpec,
        locks: Vec<File>,
        reply: oneshot::Sender<Result<T>>,
        call: impl AsyncFnOnce(&mut Device) -> Result<T, DeviceError>,
    ) {
        let result = async {
            let mut open = match self.kept.take_if(|open| open.spec == spec) {
                Some(open) => open,
                None => {
                    self.close().await;
                    let device = self.executor.open(spec.clone())?;
                    // The next run needs the fingerprint from before MaaCore was loaded.
                    let resources = self.fingerprint(&spec, true).await;
                    Open {
                        device,
                        spec,
                        resources,
                        _locks: locks,
                    }
                }
            };
            let result = call(&mut open.device).await;
            self.keep(open).await;
            result.map_err(Error::from)
        }
        .await;
        lock(&self.runs).end_operation();
        let _ = reply.send(result);
    }

    /// A fingerprint is only needed to check or keep a device.
    async fn fingerprint(&self, spec: &DeviceSpec, goes_on: bool) -> u64 {
        if self.kept.is_some() || (goes_on && !self.idle_timeout.is_zero()) {
            fingerprint(&spec.core).await
        } else {
            0
        }
    }

    async fn keep(&mut self, mut open: Open) {
        if !self.idle_timeout.is_zero() && open.device.is_connected() {
            self.kept = Some(open);
        } else {
            open.device.close().await;
        }
    }

    /// Starts a run as soon as no other program uses the device.
    ///
    /// Returns `None` if the run has ended before.
    async fn wait(
        &self,
        mut run: Handle,
        mut device: Result<Device, DeviceError>,
        spec: &DeviceSpec,
    ) -> Option<(Device, Handle)> {
        while let Err(DeviceError::InUse) = device {
            lock(&self.runs).wait_for_program(run.id);
            select! {
                () = sleep(RETRY) => {}
                () = run.cancelled() => return None,
            }
            device = self.executor.open(spec.clone());
        }
        match device {
            Ok(device) => {
                if lock(&self.runs).start(run.id) {
                    return Some((device, run));
                }
                device.close().await;
            }
            Err(error) => {
                let error = Some(error.to_string());
                lock(&self.runs).abandon(run.id, Outcome::Failed, error);
            }
        }
        None
    }

    /// Adds a run that must not wait, and starts it.
    ///
    /// Returns `None` if there is no such run, because the device could not be opened.
    fn start_now(
        &self,
        info: RunInfo,
        owner: Option<SharedRuns>,
        device: Result<Device, DeviceError>,
        reply: oneshot::Sender<Result<SubmittedRun>>,
    ) -> Option<(Device, Handle)> {
        let added = {
            let mut runs = lock(&self.runs);
            runs.release(&info.device);
            device.map_err(Error::from).and_then(|device| {
                let (run, info, notifications) = runs.add(info)?;
                runs.start(run.id);
                Ok((device, run, info, notifications))
            })
        };
        let (started, answer) = match added {
            Ok((device, run, info, notifications)) => {
                let submitted = SubmittedRun::new(info, notifications, owner);
                (Some((device, run)), Ok(submitted))
            }
            Err(error) => (None, Err(error)),
        };
        // If the client has gone in the meantime, this drops the run and thereby cancels it, unless
        // it is detached.
        let _ = reply.send(answer);
        started
    }

    /// Returns the device that was kept open. Closes it instead if MaaCore has to be loaded again.
    async fn reuse(&mut self, spec: &DeviceSpec, resources: u64) -> Option<Device> {
        let same = |open: &mut Open| open.spec == *spec && open.resources == resources;
        if let Some(open) = self.kept.take_if(same) {
            return Some(open.device);
        }
        self.close().await;
        None
    }
}

/// Executes a plan and returns the final status, or `None` if the run was interrupted by an
/// internal error.
async fn execute(
    device: &mut Device,
    plan: RunPlan,
    run: &mut Handle,
    runs: &SharedRuns,
) -> Option<RunStatus> {
    let mut status = RunStatus::new(&plan);
    let (execution, mut events) = device.run(plan).ok()?;
    let mut cancelled = false;
    loop {
        select! {
            event = events.recv() => {
                let event = event?;
                status.apply(&event);
                if matches!(event, Event::Phase(Phase::Finished(_))) {
                    return Some(status);
                }
                lock(runs).progress(run.id, &status, event);
            }
            () = run.cancelled(), if !cancelled => {
                cancelled = true;
                execution.cancel();
            }
        }
    }
}
