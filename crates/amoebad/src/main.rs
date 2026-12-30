// SPDX-License-Identifier: Apache-2.0
//! `amoeba serve` is the daemon. Every other command sends it an order.

mod asks;
mod cluster;
mod daemon;
mod dish;
mod disk;
mod divide;
mod family;
mod groups;
mod held;
mod programs;
mod record;
mod strays;
mod tend;
mod wire;

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::Parser;
use daemon::{Answer, Order, Places, Shown};
use divide::Division;
use family::{Member, Watch};

/// Divide a running virtax machine in two without dropping its callers
#[derive(Parser)]
#[command(version)]
struct Words {
    /// Socket where the daemon takes orders
    #[arg(long, global = true, default_value = "/run/amoeba/amoeba.sock")]
    socket: PathBuf,
    /// Print the answer as JSON
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(clap::Subcommand)]
enum Command {
    /// Run the daemon, as root, on the worker that has the machines
    Serve(Places),
    #[command(flatten)]
    Order(Order),
}

fn main() -> ExitCode {
    let words = Words::parse();
    let done = match words.command {
        Command::Serve(places) => tokio::runtime::Runtime::new()
            .map_err(Into::into)
            .and_then(|runtime| runtime.block_on(daemon::serve(places, words.socket)))
            .map(|()| ExitCode::SUCCESS),
        Command::Order(Order::Heard { line }) if line == "-" => relay(&words.socket),
        Command::Order(mut order) => {
            order.complete().and_then(|()| give(&words.socket, &order)).map(|answer| show(&answer, words.json))
        }
    };
    done.unwrap_or_else(|error| {
        eprintln!("amoeba: {error:#}");
        ExitCode::FAILURE
    })
}

/// Passes every line of standard input to the daemon, and prints it too.
fn relay(socket: &PathBuf) -> Result<ExitCode> {
    for line in std::io::stdin().lines() {
        let line = line?;
        println!("{line}");
        if let Answer::Failed(why) = give(socket, &Order::Heard { line })? {
            eprintln!("amoeba: {why}");
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn give(socket: &PathBuf, order: &Order) -> Result<Answer> {
    let mut stream = UnixStream::connect(socket)
        .with_context(|| format!("no daemon at {}: is amoeba serve running, and are you root?", socket.display()))?;
    writeln!(stream, "{}", serde_json::to_string(order)?)?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line)?;
    serde_json::from_str(&line).context("the daemon ended before it answered: see its log")
}

fn show(answer: &Answer, json: bool) -> ExitCode {
    if json {
        println!("{}", serde_json::to_string(answer).expect("an answer is JSON"));
    }
    match answer {
        Answer::Failed(why) => {
            eprintln!("amoeba: {why}");
            return ExitCode::FAILURE;
        }
        _ if json => {}
        Answer::Said(what) => println!("{what}"),
        Answer::Divided(division) => show_division(division),
        Answer::Families(families) => families.iter().for_each(show_family),
    }
    ExitCode::SUCCESS
}

fn show_division(it: &Division) {
    println!("{} is born of {}", it.daughter, it.mother);
    println!("  {} connections moved to her, {} stayed", it.moved, it.stayed);
    println!("  the gate was shut for {:.0} ms", it.gate_shut_ms);
    for (step, ms) in &it.steps {
        println!("    {step:<12} {ms:>8.1} ms");
    }
    if let Some(it) = &it.swapped {
        println!(
            "  fakes in {} places in files and {} in memory, after {} passes",
            it.in_files, it.in_memory, it.passes
        );
    }
    println!("  {} strays left after {} rounds", it.strays_left, it.rounds);
    if let Some(path) = &it.recording {
        println!("  recorded at {}", path.display());
    }
    it.remarks.iter().for_each(|remark| println!("  {remark}"));
}

fn show_family(it: &Shown) {
    let ports: Vec<String> = it.family.ports.iter().map(ToString::to_string).collect();
    let together = |ports: &BTreeSet<u16>| ports.iter().map(ToString::to_string).collect::<Vec<_>>().join(",");
    println!("the family at {}, ports {}", it.family.address, ports.join(" "));
    if let Some(asks) = &it.family.asks {
        println!("  callers at {} are grouped by {:?}", together(&asks.ports), asks.by);
    }
    if it.family.stateful {
        println!("  it keeps something that has to last: a daughter goes only with --lose-state");
    }
    println!("  divides only when virtax can write a member's memory down within {} s", it.family.written_within);
    if let Some(watch) = &it.family.watch {
        let Watch { above, below, seconds, at_most } = watch;
        let shrinks = if it.family.stateful { "never shrinks" } else { &format!("shrinks below {below}%") };
        println!("  divides above {above}% and {shrinks}, after {seconds} s, up to {at_most} members");
    }
    println!("  {:<26} {:<10} {:<15} {:>8} {:>6}", "MACHINE", "GENERATION", "ADDRESS", "CALLERS", "LOAD");
    let of = it.connections.iter().zip(&it.loads).enumerate();
    for (member, (at, (callers, load))) in it.family.members.iter().zip(of) {
        let callers = callers.map_or("?".into(), |callers| callers.to_string());
        let load = load.map_or("?".into(), |load| format!("{load:.0}%"));
        let more = match member {
            Member { leaving: true, .. } => "  leaving: no newcomers",
            Member { isolated: true, .. } => "  isolated",
            _ => "",
        };
        println!(
            "  {:<26} {:<10} {:<15} {callers:>8} {load:>6}{more}",
            member.machine, member.generation, member.address
        );
        let pinned = |at: &usize| if it.family.groups[*at].pinned { " (pinned)" } else { "" };
        let groups = it.family.groups_of(member.tap).into_iter();
        let groups = groups.map(|at| together(&it.family.groups[at].ports) + pinned(&at));
        let groups: Vec<String> = groups.collect();
        if !groups.is_empty() {
            println!("    has the groups at {}", groups.join(" "));
        }
        if it.family.asks.is_some() {
            println!("    has {} groups that were asked for", it.asked.get(at).copied().unwrap_or_default());
        }
    }
}
