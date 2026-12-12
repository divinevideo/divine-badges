//! 30 Days of Divine quest service (divinevideo/divine-badges#37).

#[cfg(target_arch = "wasm32")]
pub mod adapters;
pub mod calendar;
pub mod enrollment;
pub mod handlers;
pub mod model;
pub mod nip98;
pub mod progress;
pub mod repository;
pub mod routes;
