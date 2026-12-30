// SPDX-License-Identifier: Apache-2.0
//! Compiles the BPF programs. They are in C: one short file is easy to audit.
use std::{env, process::Command};

fn main() {
    println!("cargo::rerun-if-changed=../../bpf");
    let out = env::var("OUT_DIR").expect("cargo sets OUT_DIR") + "/amoeba.bpf.o";
    let headers = format!("-I/usr/include/{}-linux-gnu", env::consts::ARCH);
    let built = Command::new("clang")
        .args([
            "-O2",
            "-g",
            "-Wall",
            "-Werror",
            "-target",
            "bpf",
            "-mcpu=v3",
            &headers,
            "-c",
            "../../bpf/amoeba.bpf.c",
            "-o",
            &out,
        ])
        .status()
        .expect("clang builds the programs");
    assert!(built.success(), "clang could not build bpf/amoeba.bpf.c");
}
