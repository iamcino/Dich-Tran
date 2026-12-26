use std::{
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use dt_protocol::{Command, Receipt, Side, Snapshot};

use crate::{HostError, Journal, MatchHost, SavedClock, Seat};

type ResultReply<E> = Sender<Result<Receipt, HostError<E>>>;
enum Message<E> {
    Execute(Seat, Command, ResultReply<E>),
    State(Sender<(Snapshot, SavedClock)>),
    Shutdown,
}

/// Owns one host on a single consumer thread. Even if the UI is hidden, its deadline
/// wakes independently. Snapshot updates are emitted only after a successful append.
pub struct MatchActor<E> {
    queue: Sender<Message<E>>,
    updates: Receiver<Snapshot>,
    faults: Receiver<String>,
    red: Seat,
    black: Seat,
    viewer: Seat,
    thread: Option<JoinHandle<()>>,
}

impl<E: std::error::Error + Send + Sync + 'static> MatchActor<E> {
    pub fn spawn<J: Journal<Error = E> + Send + 'static>(mut host: MatchHost<J>) -> Self {
        let (queue, messages) = mpsc::channel();
        let (publish, updates) = mpsc::channel();
        let (report, faults) = mpsc::channel();
        let red = host.local_seat(Side::Red);
        let black = host.local_seat(Side::Black);
        let viewer = host.spectator();
        let thread = thread::spawn(move || {
            let _ = publish.send(host.snapshot().clone());
            let mut retry_at = None;
            loop {
                // Prioritize a due timer over a backlog of read-only queries or
                // duplicate commands. A full queue cannot starve expiration.
                let now = Instant::now();
                if retry_at
                    .or_else(|| host.deadline())
                    .is_some_and(|deadline| deadline <= now)
                {
                    match host.expire(now) {
                        Ok(changed) => {
                            retry_at = None;
                            if changed {
                                let _ = publish.send(host.snapshot().clone());
                            }
                        }
                        Err(e) => {
                            let _ = report.send(e.to_string());
                            retry_at = Some(now + Duration::from_secs(1));
                        }
                    }
                }
                let next = match retry_at.or_else(|| host.deadline()) {
                    Some(deadline) => {
                        messages.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                    }
                    None => messages.recv().map_err(|_| RecvTimeoutError::Disconnected),
                };
                let previous_rev = host.snapshot().rev;
                match next {
                    Ok(Message::Execute(seat, command, answer)) => {
                        let result = host.execute(&seat, &command, Instant::now());
                        let _ = answer.send(result);
                    }
                    Ok(Message::State(answer)) => {
                        let _ = answer
                            .send((host.snapshot().clone(), host.clock().save(Instant::now())));
                    }
                    Ok(Message::Shutdown) | Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) => {
                        retry_at = match host.expire(Instant::now()) {
                            Ok(_) => None,
                            Err(e) => {
                                let _ = report.send(e.to_string());
                                // A write error must not spin or publish uncommitted state.
                                Some(Instant::now() + Duration::from_secs(1))
                            }
                        };
                    }
                }
                if host.snapshot().rev != previous_rev {
                    retry_at = None;
                    let _ = publish.send(host.snapshot().clone());
                }
            }
        });
        Self {
            queue,
            updates,
            faults,
            red,
            black,
            viewer,
            thread: Some(thread),
        }
    }

    pub fn seat(&self, side: Side) -> Seat {
        match side {
            Side::Red => self.red.clone(),
            Side::Black => self.black.clone(),
        }
    }
    pub fn spectator(&self) -> Seat {
        self.viewer.clone()
    }
    /// Queues a command without blocking the caller. Its response is a distinct receiver.
    pub fn submit(&self, seat: Seat, command: Command) -> Receiver<Result<Receipt, HostError<E>>> {
        let (send, receive) = mpsc::channel();
        let _ = self.queue.send(Message::Execute(seat, command, send));
        receive
    }
    pub fn state(&self) -> Option<(Snapshot, SavedClock)> {
        let (send, receive) = mpsc::channel();
        self.queue.send(Message::State(send)).ok()?;
        receive.recv().ok()
    }
    pub fn updates(&self) -> &Receiver<Snapshot> {
        &self.updates
    }
    pub fn faults(&self) -> &Receiver<String> {
        &self.faults
    }
}

impl<E> Drop for MatchActor<E> {
    fn drop(&mut self) {
        let _ = self.queue.send(Message::Shutdown);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
