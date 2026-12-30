// SPDX-License-Identifier: Apache-2.0
//! What a machine does when it starts as a copy of another one.
//!
//! `guest/newborn.c` is the reference: it does the same four things in the same order. [`links::hold`] says why the
//! order matters.

pub mod cookies;
pub mod fresh;
pub mod hooks;
pub mod links;
mod memory;
pub mod program;
pub mod service;
pub mod sockets;
pub mod swap;

pub mod proto {
    pub mod amoeba {
        tonic::include_proto!("amoeba.v1");
    }
    pub mod init {
        tonic::include_proto!("virtax.init");
    }
}
