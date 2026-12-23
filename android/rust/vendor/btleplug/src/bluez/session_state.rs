use crate::{Error, Result};
use bluez_async::{CharacteristicId, DescriptorId, DeviceId};
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex, Weak};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};

/// Maximum number of concurrent `get_descriptors()` D-Bus calls across the entire `Manager`
/// session, keeping pending replies well below `dbus-daemon`'s default limit of 128 even when
/// multiple peripherals run `discover_services()` concurrently.
const MAX_SESSION_DESCRIPTOR_LOOKUPS: usize = 32;

/// Maximum number of concurrent in-flight D-Bus read calls (`ReadValue`) per device.
const MAX_CONCURRENT_READS_PER_DEVICE: usize = 8;

/// Maximum number of concurrent in-flight D-Bus read calls (`ReadValue`) across the entire
/// `Manager` session, keeping total pending replies well below `dbus-daemon`'s default limit of
/// 128 so stalled reads cannot starve other peripherals or `disconnect()`.
const MAX_SESSION_CONCURRENT_READS: usize = 64;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) enum ReadKey {
    Characteristic(CharacteristicId),
    Descriptor(DescriptorId),
}

type ReadLocks = HashMap<ReadKey, Weak<tokio::sync::Mutex<()>>>;

#[derive(Debug, Default)]
struct DeviceConnectState {
    waiters: usize,
    initiated_connect: bool,
    next_withdrawal_id: u64,
    pending_withdrawal: Option<(u64, watch::Receiver<bool>)>,
}

struct ConnectGuard<D, DFut>
where
    D: FnOnce() -> DFut + Send,
    DFut: Future<Output = ()> + Send + 'static,
{
    state: Arc<Mutex<DeviceConnectState>>,
    start_disconnect: Option<D>,
    active: bool,
}

impl<D, DFut> ConnectGuard<D, DFut>
where
    D: FnOnce() -> DFut + Send,
    DFut: Future<Output = ()> + Send + 'static,
{
    fn mark_succeeded(&mut self) {
        if !self.active {
            return;
        }
        self.active = false;
        let mut guard = self.state.lock().unwrap();
        guard.waiters = guard.waiters.saturating_sub(1);
        guard.initiated_connect = false;
    }

    fn cancel_before_connect(&mut self) {
        if !self.active {
            return;
        }
        self.active = false;
        let mut guard = self.state.lock().unwrap();
        guard.waiters = guard.waiters.saturating_sub(1);
        if guard.waiters == 0 {
            guard.initiated_connect = false;
        }
    }

    fn finish_failed(&mut self) -> Option<watch::Receiver<bool>> {
        if !self.active {
            return None;
        }
        self.active = false;
        let mut guard = self.state.lock().unwrap();
        guard.waiters = guard.waiters.saturating_sub(1);
        if guard.waiters == 0 && guard.initiated_connect {
            guard.initiated_connect = false;
            guard.next_withdrawal_id += 1;
            let withdrawal_id = guard.next_withdrawal_id;
            let (tx, rx) = watch::channel(false);
            guard.pending_withdrawal = Some((withdrawal_id, rx.clone()));
            let state = self.state.clone();
            let disconnect_fut = (self.start_disconnect.take().expect("called once"))();
            drop(guard);

            tokio::spawn(async move {
                struct WithdrawalCleanup {
                    state: Arc<Mutex<DeviceConnectState>>,
                    withdrawal_id: u64,
                    tx: watch::Sender<bool>,
                }

                impl Drop for WithdrawalCleanup {
                    fn drop(&mut self) {
                        if let Ok(mut guard) = self.state.lock()
                            && guard
                                .pending_withdrawal
                                .as_ref()
                                .is_some_and(|(id, _)| *id == self.withdrawal_id)
                        {
                            guard.pending_withdrawal = None;
                        }
                        let _ = self.tx.send(true);
                    }
                }

                let _cleanup = WithdrawalCleanup {
                    state,
                    withdrawal_id,
                    tx,
                };
                disconnect_fut.await;
            });

            Some(rx)
        } else {
            None
        }
    }
}

impl<D, DFut> Drop for ConnectGuard<D, DFut>
where
    D: FnOnce() -> DFut + Send,
    DFut: Future<Output = ()> + Send + 'static,
{
    fn drop(&mut self) {
        let _ = self.finish_failed();
    }
}

/// Shared per-`Manager` BlueZ session coordination state.
#[derive(Clone, Debug)]
pub(crate) struct SessionState {
    descriptor_lookup_semaphore: Arc<Semaphore>,
    session_read_semaphore: Arc<Semaphore>,
    device_read_semaphores: Arc<Mutex<HashMap<DeviceId, Weak<Semaphore>>>>,
    read_locks: Arc<Mutex<ReadLocks>>,
    connect_states: Arc<Mutex<HashMap<DeviceId, Weak<Mutex<DeviceConnectState>>>>>,
}

impl SessionState {
    pub(crate) fn new() -> Self {
        Self {
            descriptor_lookup_semaphore: Arc::new(Semaphore::new(MAX_SESSION_DESCRIPTOR_LOOKUPS)),
            session_read_semaphore: Arc::new(Semaphore::new(MAX_SESSION_CONCURRENT_READS)),
            device_read_semaphores: Arc::new(Mutex::new(HashMap::new())),
            read_locks: Arc::new(Mutex::new(HashMap::new())),
            connect_states: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub(crate) async fn acquire_descriptor_lookup_permit(&self) -> OwnedSemaphorePermit {
        self.descriptor_lookup_semaphore
            .clone()
            .acquire_owned()
            .await
            .expect("descriptor lookup semaphore is never closed")
    }

    fn device_read_semaphore(&self, device: &DeviceId) -> Arc<Semaphore> {
        let mut semaphores = self.device_read_semaphores.lock().unwrap();
        if let Some(existing) = semaphores.get(device).and_then(Weak::upgrade) {
            return existing;
        }
        semaphores.retain(|_, weak| weak.strong_count() > 0);
        let semaphore = Arc::new(Semaphore::new(MAX_CONCURRENT_READS_PER_DEVICE));
        semaphores.insert(device.clone(), Arc::downgrade(&semaphore));
        semaphore
    }

    fn device_connect_state(&self, device: &DeviceId) -> Arc<Mutex<DeviceConnectState>> {
        let mut states = self.connect_states.lock().unwrap();
        if let Some(existing) = states.get(device).and_then(Weak::upgrade) {
            return existing;
        }
        states.retain(|_, weak| weak.strong_count() > 0);
        let state = Arc::new(Mutex::new(DeviceConnectState::default()));
        states.insert(device.clone(), Arc::downgrade(&state));
        state
    }

    /// Coordinates per-device `connect()` attempts so that cancelling or failing the last
    /// caller of a freshly initiated connection withdraws it via `start_disconnect`, while
    /// preserving already-connected links, concurrent waiters, and immediate retries.
    pub(crate) async fn connect_coordinated<IC, ICFut, F, C, CFut, D, DFut>(
        &self,
        device: &DeviceId,
        mut is_connected: IC,
        mut on_fresh_connect: F,
        start_connect: C,
        start_disconnect: D,
    ) -> Result<()>
    where
        IC: FnMut() -> ICFut,
        ICFut: Future<Output = Result<bool>> + Send,
        F: FnMut() -> Result<()>,
        C: FnOnce() -> CFut,
        CFut: Future<Output = Result<()>> + Send,
        D: FnOnce() -> DFut + Send,
        DFut: Future<Output = ()> + Send + 'static,
    {
        let state = self.device_connect_state(device);

        let is_fresh_connect = loop {
            let pending_withdrawal = {
                let mut guard = state.lock().unwrap();
                if let Some((_, rx)) = &guard.pending_withdrawal {
                    Some(rx.clone())
                } else if guard.waiters > 0 {
                    guard.waiters += 1;
                    break false;
                } else {
                    None
                }
            };

            if let Some(mut rx) = pending_withdrawal {
                let _ = rx.wait_for(|&done| done).await;
                continue;
            }

            let already_connected = is_connected().await?;

            let mut guard = state.lock().unwrap();
            if guard.pending_withdrawal.is_some() {
                continue;
            }
            if guard.waiters > 0 {
                guard.waiters += 1;
                break false;
            }
            guard.waiters = 1;
            if !already_connected {
                guard.initiated_connect = true;
                break true;
            }
            break false;
        };

        let mut connect_guard = ConnectGuard {
            state,
            start_disconnect: Some(start_disconnect),
            active: true,
        };

        if is_fresh_connect && let Err(err) = on_fresh_connect() {
            connect_guard.cancel_before_connect();
            return Err(err);
        }

        match start_connect().await {
            Ok(()) => {
                connect_guard.mark_succeeded();
                Ok(())
            }
            Err(err) => {
                if let Some(mut rx) = connect_guard.finish_failed() {
                    let _ = rx.wait_for(|&done| done).await;
                }
                Err(err)
            }
        }
    }

    /// Reads can have side effects. Serialize them per attribute without sharing results.
    pub(crate) async fn read_serialized<F, Fut>(
        &self,
        device: &DeviceId,
        key: ReadKey,
        start_read: F,
    ) -> Result<Vec<u8>>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<Vec<u8>>> + Send + 'static,
    {
        let lock = {
            let mut locks = self.read_locks.lock().unwrap();
            if let Some(existing) = locks.get(&key).and_then(Weak::upgrade) {
                existing
            } else {
                locks.retain(|_, weak| weak.strong_count() > 0);
                let lock = Arc::new(tokio::sync::Mutex::new(()));
                locks.insert(key, Arc::downgrade(&lock));
                lock
            }
        };
        let attribute_guard = lock.lock_owned().await;

        // Acquire the per-device permit before the session permit so waiting tasks for one slow
        // device cannot hold session permits and starve other devices.
        let device_permit = self
            .device_read_semaphore(device)
            .acquire_owned()
            .await
            .expect("device read semaphore is never closed");
        let session_permit = self
            .session_read_semaphore
            .clone()
            .acquire_owned()
            .await
            .expect("session read semaphore is never closed");

        // A dropped caller must not release capacity while D-Bus still owes a reply.
        let read = start_read();
        tokio::spawn(async move {
            let _guards = (attribute_guard, device_permit, session_permit);
            read.await
        })
        .await
        .map_err(|err| Error::RuntimeError(format!("GATT read task failed: {err}")))?
    }
}

