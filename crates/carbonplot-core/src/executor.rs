//! Core-owned bounded Rayon pool; hosts can share an existing bounded pool.
use crate::{Error, Result};
use rayon::{ThreadPool, ThreadPoolBuilder};
use std::sync::Arc;

pub const MAX_WORKERS: usize = 8;

#[derive(Clone)]
pub struct Executor {
    pool: Arc<ThreadPool>,
}

impl Executor {
    /// Build a pool using min(available parallelism, 8).
    pub fn with_available_workers() -> Result<Self> {
        let workers = std::thread::available_parallelism()
            .map(usize::from)
            .unwrap_or(1)
            .min(MAX_WORKERS);
        Self::new(workers)
    }

    pub fn new(workers: usize) -> Result<Self> {
        validate_workers(workers)?;
        Self::with_worker_limit(workers, MAX_WORKERS)
    }

    /// Explicit host budget. Never request more threads than Rayon can provide.
    pub fn with_worker_limit(workers: usize, limit: usize) -> Result<Self> {
        let limit = limit.min(rayon::max_num_threads());
        if workers == 0 || workers > limit {
            return Err(Error::WorkerLimit { workers, limit });
        }
        let pool = ThreadPoolBuilder::new()
            .num_threads(workers)
            .thread_name(|index| format!("carbonplot-cpu-{index}"))
            .build()
            .map_err(|error| Error::PoolBuild(error.to_string()))?;
        Ok(Self {
            pool: Arc::new(pool),
        })
    }

    pub fn from_pool(pool: Arc<ThreadPool>) -> Result<Self> {
        validate_workers(pool.current_num_threads())?;
        Ok(Self { pool })
    }

    pub fn worker_count(&self) -> usize {
        self.pool.current_num_threads()
    }

    pub fn pool(&self) -> Arc<ThreadPool> {
        Arc::clone(&self.pool)
    }

    /// Independent kernels must retain input order and sequential reductions.
    /// Rayon itself does not guarantee byte-identical arbitrary parallel reductions.
    pub fn install<F, T>(&self, operation: F) -> T
    where
        F: FnOnce() -> T + Send,
        T: Send,
    {
        self.pool.install(operation)
    }
}

fn validate_workers(workers: usize) -> Result<()> {
    if !(1..=MAX_WORKERS).contains(&workers) {
        return Err(Error::InvalidWorkerCount(workers));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rayon::prelude::*;

    #[test]
    fn bounded_and_injected_pools() {
        assert_eq!(Executor::with_worker_limit(9, 9).unwrap().worker_count(), 9);
        assert!(Executor::with_worker_limit(9, 8).is_err());
        for count in [0, 9, usize::MAX] {
            assert!(
                matches!(Executor::new(count), Err(Error::InvalidWorkerCount(n)) if n == count)
            );
        }
        let executor = Executor::with_available_workers().unwrap();
        assert!((1..=8).contains(&executor.worker_count()));
        let pool = Executor::new(2).unwrap().pool();
        let injected = Executor::from_pool(Arc::clone(&pool)).unwrap();
        assert!(Arc::ptr_eq(&pool, &injected.pool()));
        assert_eq!(injected.install(rayon::current_num_threads), 2);
        let oversized = ThreadPoolBuilder::new().num_threads(9).build().unwrap();
        assert!(matches!(
            Executor::from_pool(Arc::new(oversized)),
            Err(Error::InvalidWorkerCount(9))
        ));
    }

    #[test]
    fn kernels_are_byte_identical_with_one_two_four_workers() {
        let inputs: Vec<Vec<f64>> = (0..96)
            .map(|i| {
                (0..(i % 17))
                    .map(|j| ((i * 31 + j * 13) as f64).sin())
                    .collect()
            })
            .chain([vec![f64::NAN, f64::INFINITY, -0.0, 0.0], vec![7.0], vec![]])
            .collect();
        let outputs: Vec<Vec<u8>> = [1, 2, 4]
            .into_iter()
            .map(|workers| {
                Executor::new(workers).unwrap().install(|| {
                    inputs
                        .par_iter()
                        .map(|values| {
                            let mut bytes = Vec::new();
                            for value in [
                                crate::numeric::compensated(values.iter().copied()),
                                crate::numeric::mean(values.iter().copied()),
                                crate::numeric::lerp(-0.0, 0.0, 0.0),
                            ] {
                                bytes.extend(value.to_bits().to_le_bytes());
                            }
                            for violin in [false, true] {
                                bytes.extend(
                                    serde_json::to_vec(
                                        &crate::distribution::geometry_json(values, violin, 3)
                                            .unwrap(),
                                    )
                                    .unwrap(),
                                );
                            }
                            bytes
                        })
                        .collect::<Vec<_>>()
                        .concat()
                })
            })
            .collect();
        assert_eq!(outputs[0], outputs[1]);
        assert_eq!(outputs[0], outputs[2]);
    }
}
