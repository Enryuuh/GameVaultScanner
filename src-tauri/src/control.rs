//! Pausa y cancelacion cooperativas del escaneo.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Condvar, Mutex};

const RUNNING: u8 = 0;
const PAUSED: u8 = 1;
const CANCELLED: u8 = 2;

#[derive(Default)]
pub struct ScanControl {
    state: AtomicU8,
    lock: Mutex<()>,
    wake: Condvar,
}

impl ScanControl {
    pub fn begin(&self) {
        self.set(RUNNING);
    }

    pub fn cancel(&self) {
        self.set(CANCELLED);
    }

    pub fn pause(&self) {
        let _guard = self.lock.lock().unwrap();
        // Pausar un escaneo ya cancelado lo dejaria colgado.
        let _ = self.state.compare_exchange(RUNNING, PAUSED, Ordering::SeqCst, Ordering::SeqCst);
    }

    pub fn resume(&self) {
        {
            let _guard = self.lock.lock().unwrap();
            let _ = self.state.compare_exchange(PAUSED, RUNNING, Ordering::SeqCst, Ordering::SeqCst);
        }
        self.wake.notify_all();
    }

    pub fn cancelled(&self) -> bool {
        self.state.load(Ordering::Relaxed) == CANCELLED
    }

    /// Espera si esta en pausa. Devuelve `false` cuando hay que abandonar.
    ///
    /// Se llama una vez por carpeta: el caso normal es una sola lectura atomica.
    #[inline]
    pub fn proceed(&self) -> bool {
        match self.state.load(Ordering::Relaxed) {
            RUNNING => true,
            CANCELLED => false,
            _ => self.wait(),
        }
    }

    #[cold]
    fn wait(&self) -> bool {
        let guard = self.lock.lock().unwrap();
        let _guard = self
            .wake
            .wait_while(guard, |_| self.state.load(Ordering::SeqCst) == PAUSED)
            .unwrap();
        !self.cancelled()
    }

    fn set(&self, state: u8) {
        {
            let _guard = self.lock.lock().unwrap();
            self.state.store(state, Ordering::SeqCst);
        }
        self.wake.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{mpsc, Arc};
    use std::time::Duration;

    fn worker(ctl: &Arc<ScanControl>) -> mpsc::Receiver<bool> {
        let (tx, rx) = mpsc::channel();
        let ctl = ctl.clone();
        std::thread::spawn(move || tx.send(ctl.proceed()));
        rx
    }

    #[test]
    fn cancelar_en_pausa_suelta_a_los_que_esperan() {
        let ctl = Arc::new(ScanControl::default());
        ctl.pause();
        let rx = worker(&ctl);
        assert!(rx.recv_timeout(Duration::from_millis(80)).is_err(), "deberia seguir esperando");
        ctl.cancel();
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)), Ok(false));
    }

    #[test]
    fn reanudar_continua() {
        let ctl = Arc::new(ScanControl::default());
        ctl.pause();
        let rx = worker(&ctl);
        ctl.resume();
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)), Ok(true));
    }

    #[test]
    fn pausar_tras_cancelar_no_cuelga() {
        let ctl = ScanControl::default();
        ctl.cancel();
        ctl.pause();
        assert!(!ctl.proceed());
        ctl.begin();
        assert!(ctl.proceed());
    }
}
