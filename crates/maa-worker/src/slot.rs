use log::{debug, warn};

use crate::{CallError, CoreSpec, Error, Launcher, Result, Worker, fingerprint::Fingerprint};

/// Keeps a worker between runs.
///
/// Process-wide settings cannot be changed in a running worker, so the slot replaces the worker
/// instead. The instance, its connection and its tasks are lost together with the worker, so
/// nothing that must survive may be kept there.
pub struct WorkerSlot {
    launcher: Launcher,
    current: Option<Loaded>,
}

struct Loaded {
    worker: Worker,
    key: Key,
}

#[derive(PartialEq, Eq)]
struct Key {
    spec: CoreSpec,
    files: Fingerprint,
}

impl WorkerSlot {
    pub fn new(launcher: Launcher) -> Self {
        Self {
            launcher,
            current: None,
        }
    }

    /// Get a worker that has loaded exactly the given settings and the files installed now.
    ///
    /// Use [`Worker::id`] to tell whether the worker was replaced. Fails with
    /// [`CallError::Busy`] instead of replacing a worker that is running tasks.
    pub fn ensure(&mut self, spec: &CoreSpec) -> Result<&mut Worker> {
        // Taken before loading: a change during loading must not go unnoticed.
        let key = Key {
            spec: spec.clone(),
            files: Fingerprint::of(spec).map_err(Error::Inspect)?,
        };

        if !self
            .current
            .as_mut()
            .is_some_and(|current| current.key == key && current.worker.is_alive())
        {
            self.release()?;
        }

        let loaded = match self.current.take() {
            Some(loaded) => loaded,
            None => Loaded {
                worker: self.launcher.launch(spec)?,
                key,
            },
        };
        Ok(&mut self.current.insert(loaded).worker)
    }

    /// End the worker so that the files it uses can be replaced. The next
    /// [`ensure`](Self::ensure) starts a new one.
    ///
    /// Fails with [`CallError::Busy`] if the worker is running tasks.
    pub fn release(&mut self) -> Result<()> {
        let Some(mut loaded) = self.current.take() else {
            return Ok(());
        };

        if matches!(loaded.worker.running(), Ok(true)) {
            self.current = Some(loaded);
            return Err(CallError::Busy.into());
        }
        // Whatever goes wrong here, the process is gone afterwards.
        let id = loaded.worker.id();
        match loaded.worker.shutdown() {
            Ok(()) => debug!("Released MaaCore worker {id}"),
            Err(error) => warn!("MaaCore worker {id} did not shut down normally: {error}"),
        }
        Ok(())
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::fs;

    use super::*;
    use crate::{OcrDevice, testing};

    #[test]
    fn replaces_worker_only_when_needed() {
        let dir = tempfile::tempdir().unwrap();
        let mut spec = testing::spec(dir.path());
        let mut slot = WorkerSlot::new(testing::launcher("ok"));

        let first = slot.ensure(&spec).unwrap().id();
        assert_eq!(slot.ensure(&spec).unwrap().id(), first);

        fs::write(&spec.library, "updated").unwrap();
        let updated = slot.ensure(&spec).unwrap().id();
        assert_ne!(updated, first);

        spec.ocr = Some(OcrDevice::Cpu);
        let reconfigured = slot.ensure(&spec).unwrap().id();
        assert_ne!(reconfigured, updated);

        slot.release().unwrap();
        slot.release().unwrap();
        assert_ne!(slot.ensure(&spec).unwrap().id(), reconfigured);
    }

    #[test]
    fn replaces_dead_worker() {
        let dir = tempfile::tempdir().unwrap();
        let spec = testing::spec(dir.path());
        let mut slot = WorkerSlot::new(testing::launcher("crash"));

        let worker = slot.ensure(&spec).unwrap();
        let id = worker.id();
        assert!(worker.start().is_err());
        assert_ne!(slot.ensure(&spec).unwrap().id(), id);
    }

    #[test]
    fn keeps_busy_worker() {
        let dir = tempfile::tempdir().unwrap();
        let spec = testing::spec(dir.path());
        let mut slot = WorkerSlot::new(testing::launcher("busy"));
        let id = slot.ensure(&spec).unwrap().id();

        let busy = |error| matches!(error, Error::Call(CallError::Busy));
        assert!(slot.release().is_err_and(busy));
        let other = CoreSpec {
            ocr: Some(OcrDevice::Cpu),
            ..spec.clone()
        };
        assert!(slot.ensure(&other).is_err_and(busy));
        assert_eq!(slot.ensure(&spec).unwrap().id(), id);
    }
}
