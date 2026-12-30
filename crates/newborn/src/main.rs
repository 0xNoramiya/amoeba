// SPDX-License-Identifier: Apache-2.0
//! `newborn serve SOCKET` is the guest service. It uses `newborn within` to run the operator's commands. The other
//! commands are for use by hand. All but `cookies` are those of `guest/newborn.c`.

use std::ffi::OsString;
use std::net::Ipv4Addr;
use std::path::Path;
use std::time::Instant;

use anyhow::Context;
use newborn::{cookies, fresh, links, program, service, sockets};

const USAGE: &str =
    "newborn serve SOCKET | hold A.B.C.D | release A.B.C.D | fresh | sockets | cookies PORT... | within PID COMMAND...";

fn main() -> anyhow::Result<()> {
    let words: Vec<OsString> = std::env::args_os().skip(1).collect();
    let texts: Vec<&str> = words.iter().map(|word| word.to_str().unwrap_or_default()).collect();
    match texts[..] {
        ["serve", _] => tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(service::serve(Path::new(&words[1])))?,
        ["hold", family] => {
            let held = links::hold(address(family)?)?;
            held.failed.iter().for_each(|failed| eprintln!("{failed}"));
            println!("holds {family} and {} more for now", held.borrowed.len());
        }
        ["release", family] => {
            println!("let go of {}", links::release(&links::others_on_loopback(address(family)?)?)?);
        }
        ["fresh"] => {
            let start = Instant::now();
            let done = fresh::fresh(Path::new("/proc"))?;
            let ms = start.elapsed().as_secs_f64() * 1e3;
            println!("processes={} wiped={} generators={} ms={ms:.1}", done.processes, done.wiped, done.generators);
            anyhow::ensure!(done.stale.is_empty(), "not fresh: {}", done.stale.join("; "));
        }
        ["sockets"] => {
            for it in sockets::of(Path::new("/proc/self/net"))?.live {
                println!("{}:{} {}:{}", it.here, it.port, it.there, it.there_port);
            }
        }
        ["cookies", _, ..] => {
            let ports: Vec<u16> = texts[1..].iter().map(|port| port.parse()).collect::<Result<_, _>>()?;
            println!("before: {:?}", cookies::on(Path::new("/proc"), &ports)?);
        }
        ["within", pid, _, ..] => std::process::exit(program::within(pid.parse()?, &words[2..])?),
        _ => anyhow::bail!("{USAGE}"),
    }
    Ok(())
}

fn address(text: &str) -> anyhow::Result<Ipv4Addr> {
    text.parse().with_context(|| format!("{text:?} is no IPv4 address"))
}
