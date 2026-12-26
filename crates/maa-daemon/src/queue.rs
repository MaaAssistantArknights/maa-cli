use std::{fs::File, sync::Arc, time::Duration};

use log::debug;
use maa_executor::{
    Device, DeviceSpec, Error as DeviceError, Event, Executor, Outcome, Phase, RunPlan, RunStatus,
    StopEnv,
};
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

/// A run in the queue of its device.
pub(crate) struct Job {
    pub spec: DeviceSpec,
    /// The locks of the files that [`spec`](Self::spec) refers to.
    pub locks: Vec<File>,
    pub plan: RunPlan,
    pub ticket: Ticket,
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

/// The queue of a device, which executes one run after the other.
pub(crate) struct Queue {
    pub executor: Arc<Executor>,
    pub runs: SharedRuns,
    /// The time that a device is kept open without being used.
    pub idle_timeout: Duration,
    /// The device, if it is kept open since the last run.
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
            plan,
            ticket,
        } = job;
        if let Ticket::Queued(run) = &ticket
            && run.is_cancelled()
        {
            return;
        }
        let resources = fingerprint(&spec.core).await;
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

        let goes_on = !plan.close_game && plan.environment.stop == StopEnv::Never;
        let status = execute(&mut device, plan, &mut run, &self.runs).await;
        // Without a connection, the next run would have to load MaaCore again anyway.
        let keep = goes_on && !self.idle_timeout.is_zero() && device.is_connected();
        // The device must be available as soon as the run is reported as finished.
        if keep {
            self.kept = Some(Open {
                device,
                spec,
                resources,
                _locks: locks,
            });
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
