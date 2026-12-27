//! La busqueda en marcha, vista desde la ventana.
//!
//! Detenerla responde al momento aunque Windows tarde en devolver una carpeta: los hilos que
//! la esten leyendo terminan por su cuenta y su resultado se descarta.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Mutex};

use tauri::async_runtime::{channel, spawn_blocking, Sender};

use crate::control::ScanControl;

/// `None` si se detuvo.
type Outcome<T> = Result<Option<T>, String>;

struct Running<T> {
    /// Uno por busqueda: los hilos rezagados de una detenida no afectan a la siguiente.
    ctl: Arc<ScanControl>,
    end: Sender<Outcome<T>>,
}

pub struct Job<T>(Mutex<Option<Running<T>>>);

impl<T> Default for Job<T> {
    fn default() -> Self {
        Self(Mutex::new(None))
    }
}

impl<T: Send + 'static> Job<T> {
    pub async fn run(&self, work: impl FnOnce(&ScanControl) -> T + Send + 'static) -> Outcome<T> {
        // Decide el primer mensaje: terminar o detener.
        let (end, mut ended) = channel(2);
        let ctl = Arc::new(ScanControl::default());
        {
            let mut current = self.0.lock().unwrap();
            if current.is_some() {
                return Err("Ya hay una búsqueda en marcha".into());
            }
            *current = Some(Running { ctl: ctl.clone(), end: end.clone() });
        }

        spawn_blocking(move || {
            let result = catch_unwind(AssertUnwindSafe(|| work(&ctl)));
            let _ = end.try_send(result.map(Some).map_err(|_| "Error interno".to_string()));
        });

        let outcome = ended.recv().await;
        *self.0.lock().unwrap() = None;
        outcome.unwrap_or(Ok(None))
    }

    pub fn cancel(&self) {
        if let Some(running) = &*self.0.lock().unwrap() {
            running.ctl.cancel();
            let _ = running.end.try_send(Ok(None));
        }
    }

    pub fn pause(&self) {
        if let Some(running) = &*self.0.lock().unwrap() {
            running.ctl.pause();
        }
    }

    pub fn resume(&self) {
        if let Some(running) = &*self.0.lock().unwrap() {
            running.ctl.resume();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use tauri::async_runtime::block_on;

    /// Lanza una busqueda en otro hilo y espera a que haya empezado.
    fn start(job: &Arc<Job<u8>>, work: impl FnOnce(&ScanControl) -> u8 + Send + 'static) -> mpsc::Receiver<Outcome<u8>> {
        let (started, wait) = mpsc::channel();
        let (tx, rx) = mpsc::channel();
        let job = job.clone();
        std::thread::spawn(move || {
            let outcome = block_on(job.run(move |ctl| {
                started.send(()).unwrap();
                work(ctl)
            }));
            let _ = tx.send(outcome);
        });
        wait.recv().unwrap();
        rx
    }

    #[test]
    fn detener_no_espera_a_una_lectura_bloqueada_y_deja_buscar_otra_vez() {
        let job = Arc::new(Job::default());
        let (release, blocked) = mpsc::channel::<()>();
        let (seen, late) = mpsc::channel();
        // Como un disco que no contesta: no mira el control hasta que la lectura vuelve.
        let first = start(&job, move |ctl| {
            let _ = blocked.recv();
            seen.send(ctl.cancelled()).unwrap();
            1
        });

        let t = Instant::now();
        job.cancel();
        assert_eq!(first.recv_timeout(Duration::from_secs(5)).unwrap(), Ok(None));
        assert!(t.elapsed() < Duration::from_millis(500), "tardo {:?}", t.elapsed());

        // La rezagada sigue bloqueada y la nueva funciona; la rezagada sabe que esta detenida.
        let second = block_on(job.run(|ctl| if ctl.cancelled() { 0 } else { 2 }));
        assert_eq!(second, Ok(Some(2)));
        release.send(()).unwrap();
        assert_eq!(late.recv_timeout(Duration::from_secs(5)), Ok(true));
    }

    #[test]
    fn solo_una_a_la_vez() {
        let job = Arc::new(Job::default());
        let (release, blocked) = mpsc::channel::<()>();
        let first = start(&job, move |_| {
            let _ = blocked.recv();
            1
        });
        assert!(block_on(job.run(|_| 2)).is_err());
        release.send(()).unwrap();
        assert_eq!(first.recv_timeout(Duration::from_secs(5)).unwrap(), Ok(Some(1)));
    }

    #[test]
    fn un_fallo_interno_se_avisa_y_no_bloquea_la_siguiente() {
        let job = Job::<u8>::default();
        assert!(block_on(job.run(|_| panic!("a proposito"))).is_err());
        assert_eq!(block_on(job.run(|_| 3)), Ok(Some(3)));
        // Sin nada en marcha, los botones no hacen nada.
        job.cancel();
        job.pause();
        job.resume();
    }
}
