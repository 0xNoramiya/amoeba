<!-- SPDX-License-Identifier: Apache-2.0 -->
# Example: shared texts in an unmodified Etherpad

[Etherpad](https://github.com/ether/etherpad) is a server for texts that several people write at the same time. Everybody who has a text (a *pad*) open sees every letter of the others. One process has all pads, behind one port, and does not know of Amoeba. The database that the image comes with keeps everything in the memory of that process, and appends each change to a file on the machine's disk. We divide its machine while people write. People who share a pad stay together, nobody connects again, and every word is there exactly once.

**There is one condition, and it comes from browsers.** A browser sends requests for several pads through one connection, and Amoeba reads only the first request. So Etherpad needs a small proxy in front of it, in the same machine, that ends each connection after one answer. Without it, [who opens a pad after a division may land in the wrong half](#without-the-proxy).

## Setup

| | |
|---|---|
| Program | Etherpad 3.5.0, the image `etherpad/etherpad` from Docker Hub, unmodified, run with its own command as its own user |
| Machine | 2 processors and 2 GiB |
| People, in two of the tests | programs that run Etherpad's own code for the browser: its tracker of changes and its connection. They run from the same image ([`e2e/pads.mjs`](../e2e/pads.mjs)) |
| People, in the two others | pages in a headless Chrome 160, with its own keyboard and mouse events ([`e2e/pages.mjs`](../e2e/pages.mjs)) |
| Proxy | Caddy 2.11.9 |
| Server | `amoeba`, 8 processors, virtax 0.1.26, 30 December 2026 |
| Test | [`e2e/pads.py`](../e2e/pads.py) |

## How it works

The pad is a [group named in the request](group-by.md). A page has the address `/p/PAD`, and its connection for the changes names the pad too, as `padId`. Etherpad does that for proxies that share pads out among servers:

```sh
sudo amoeba adopt MACHINE --net eth0 --port 9000 --stateful \
  --group-by '(?:GET|POST) /(?:p/|socket\.io/\?(?:[^ ]*&)?padId=)([^ /?&]+)'
```

`--stateful` because the texts are changed in both halves after a division. With it no half is removed without an explicit order, and a pad never changes its half ([limits](limits.md)).

The proxy listens at port 9000 of the same machine and is copied with it, so each half has one. This is its whole configuration:

```
{
	auto_https off
	admin off
}
http://:9000 {
	@asks not header Connection *pgrade*
	header @asks Connection close
	reverse_proxy 127.0.0.1:9001
}
```

Each answer says that the connection ends with it, except for a request that asks for a WebSocket. The changes of a text go through that WebSocket, which stays open for as long as the page does, and which is what a division keeps.

## What is checked

A word that a person types contains the pad, the person and a number, so it exists once. Every fifth word is removed again. After each division everybody stops for a moment. Then the text of each pad is compared with what was typed in it, in four places: with each person in it, with a new reader, and, for two pads at a time, in Etherpad's own export. A word that is missing, there twice, or in another pad fails the test, and so does a change that arrives out of order.

Etherpad helps here: a text has a number for each change, and a client refuses one that does not follow the last. So two halves that both went on with a pad cannot look right.

**The check can fail.** `torn` divides the same machine without `--group-by`, so some people of a pad go to the other half. It passes only if the check notices.

## Results

All on 30 December 2026, on `amoeba` with virtax 0.1.26, by the test at commit a901d5d except where a row says otherwise. **Nobody was cut off in any run.** [Runs that failed](#runs-that-failed) are below.

| Test | What happened | Raw output |
|---|---|---|
| `people`: 80 people in 16 pads, then 96. The machine divides twice | 40 of 80 moved, then 24 of 48. Everybody kept the one connection. The people of each pad were together, also the 16 who came between the two divisions. After it all 1,564 words were there once, and 453 that had been removed were gone, for every person, for a new reader of each pad and in the exports | [`people.txt`](evidence/m47/people.txt) |
| `pages`: four Chrome pages in two pads, then ten, with the proxy | 2 of 4 moved. No page lost its WebSocket or opened another. The six pages that came after the division got into their pad, and each saw every word | [`pages.txt`](evidence/m47/pages.txt) |
| `torn`: the same as `people`, without `--group-by` | the check notices it, as it has to: words are missing, removed words are back, two people in one pad are at revisions 50 and 58 | [`torn.txt`](evidence/m47/torn.txt) |
| `bare`: the same as `pages`, without the proxy | the four pages that were there keep everything. Those that come later do not get in properly, [see below](#without-the-proxy) | [`bare.txt`](evidence/m47/bare.txt) |

**What people notice is a wait.** Etherpad confirms each change. In one machine that took 11 ms at most. In six divisions with 80 or 96 people the longest wait was 1.0 to 2.8 s, while the gate was shut for 0.44 to 0.62 s. Most of the rest is not the gate. We had virtax take a snapshot of the same machine alone, without Amoeba: the longest wait after it was 1.5 s (one try, in `people.txt`). After a snapshot [each page of memory is slow to touch once more](virtax-notes.md#memory-after-a-point), and a division takes two.

### Runs that failed

- All four, and `people` twice, from 14:29 to 14:31: virtax did not let the test write its program into the machine, where Etherpad runs as a user without rights. Nobody was connected yet.
- `people`, at 14:31, commit d6d9304: every check of the words failed, and all others passed. Etherpad allows ten exports per address in 90 seconds, and the test asked for more. It now exports two pads at each check.
- `torn`, at 14:32: ended without a result, because new readers could not get into a pad at all. That is a consequence of leaving out `--group-by`, and is reported as such now.
- `pages`, at 14:32, and `bare`, at 14:33, commit ff44b65: a few words were missing in all pages of a pad alike. Two pages had typed in the same place in the same moment, and Etherpad mixes the letters then. On a laptop the same happened with one machine and no virtax. Now one page types after the other.

## Without the proxy

Without the proxy, everybody who was there before the division stayed connected and saw every word. Of the six pages opened after it, three never showed the text, and the other three did not see what the rest of their pad wrote, or wrote what nobody else saw. **So a pad can then go on in two versions, one in each half.** No page could keep a WebSocket. All fell back to requests one by one, which went to one half or the other.

The browser mixes the pads up before the connection reaches Amoeba. We recorded what it does, without Amoeba: opening two pads one after the other took 7 connections. Four of them began with a request for a style sheet, a picture or a script, which names no pad, and `GET /p/beta` was the tenth request of a connection that had begun with `GET /p/alpha`. With the proxy there were 28 connections with one request each ([`browser.txt`](evidence/m47/browser.txt)).

This holds for every server whose clients are browsers, and not only for Etherpad. A server that is reached by WebSocket alone does not need the proxy: a browser opens a connection of its own for each.

## Limits

- **People who write in a pad stay in one half.** One pad with very many people cannot be divided this way.
- **What belongs to all pads is there twice after a division.** Etherpad keeps its authors and sessions in the same database as the texts. Each half has a copy of all of it from then on, and also has the pads of the other half, as they were at the division. Whoever lists all pads sees those of one half.
- **A pad whose half is lost is lost since the division.** Each half has the only copy of what was written in it. We have not tried a database outside of the machine, to which both halves would write.
- Our people write a word a second. That is not a load test of Etherpad.

## Run it

```sh
. ~/virtax.env; bash deploy/install.sh
python3 e2e/pads.py people          # 16 pads with 5 people each. Two numbers can follow
python3 e2e/pads.py torn
bash e2e/pads.sh                    # downloads Caddy into ~/etherpad
python3 e2e/pads.py pages
python3 e2e/pads.py bare
```
