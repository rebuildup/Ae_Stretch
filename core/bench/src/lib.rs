//! Bench package: see benches/kernel.rs. The lib target exists so that its
//! build script's native link flags (ref harness + libstdc++) propagate to the
//! bench/bin targets through the self-dependency.

#[allow(dead_code)]
pub struct __Link;
#[allow(dead_code)]
pub static __LINK: __Link = __Link;
