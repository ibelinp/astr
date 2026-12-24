//! ASTR receiver. Feed audio in with [`Receiver::push`], get decoded bursts out.
pub mod codec;
pub mod formats;
pub mod receiver;
pub mod report;
mod tables;
pub mod wav;
pub use receiver::{Config, Receiver, Spot};
