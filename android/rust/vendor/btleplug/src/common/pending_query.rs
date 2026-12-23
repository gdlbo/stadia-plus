use std::time::Duration;
use tokio::time::{error::Elapsed, timeout};

struct PendingQuery<C: FnOnce()>(Option<C>);

impl<C: FnOnce()> Drop for PendingQuery<C> {
    fn drop(&mut self) {
        if let Some(cancel) = self.0.take() {
            cancel();
        }
    }
}

// A completed query (including an error) no longer needs cancellation.
pub(crate) async fn wait_for_query<F: Future>(
    limit: Duration,
    query: F,
    cancel: impl FnOnce(),
) -> Result<F::Output, Elapsed> {
    let mut pending = PendingQuery(Some(cancel));
    let result = timeout(limit, query).await?;
    pending.0 = None;
    Ok(result)
}

