# A site where anybody can divide a machine

Visitors play a small game together that runs in one virtax machine. When they have eaten enough to fill the machine, one of them cuts it in two, and half of the connections go on in the copy. The page then shows each visitor which machine they were in, which one they are in now, how long they received nothing, and that their connection was never opened again. The site itself plays nothing back: every visitor sees machines and connections as they are at that moment.

It uses Amoeba v0.4.1 as it is, through its commands `adopt`, `divide` and `retire`, and changes nothing in it.

![A visitor swims in machine A among eleven programs and presses "Split machine". The page says that the memory is being copied, and messages keep coming. Then none come for 0.65 seconds, and there are two machines. The visitor is in B, and the page says: You moved from A to B. Same connection. No messages missed.](page.webp)

*One visit to the live site on 30 December 2026, at its real speed: 6.8 seconds of a [recording](../docs/evidence/m45/site.txt) by `try.mjs`. The visitor is a test program in a real browser, and the robots are programs too. The machine had 12 connections, 6 of them moved, and none was lost. The gate was shut for 523 ms, and the page received nothing for 649 ms.*

## What is moved

    browser ==HTTPS==> boxd's proxy --TCP--> machine
             stays                   moves

The browser's own connection ends at boxd's proxy. The proxy opens one TCP connection to the machine for each WebSocket, and that is the connection Amoeba divides. The proxy is not told about it. The page says this too.

## Its parts

| File | Where it runs | What it may do |
|---|---|---|
| `cell.mjs`, `world.mjs`, `socket.mjs`, `web.mjs` | in the machines | The game. Everything that visitors send ends here. It opens no connections itself |
| `door.mjs` | on the server, as a user without privileges | Serves the page while there is no machine, and sets the time of one file when a visitor comes |
| `programs.mjs` | on the server, as a user without privileges | Runs the programs that play along, shown as robots. It can reach only the machines |
| `keeper.mjs`, `rules.mjs` | on the server, with virtax's key | Creates, divides and removes the machines, and lets the server sleep. It accepts no connections. It asks the machines for their state, and takes only numbers, yes or no, and hashed addresses from them |
| `front/`, `page.mjs` | | The page. `page.mjs` builds one file from it that contains its drawings and typefaces (DynaPuff, Titan One, DM Sans and Caveat, under the licenses beside them) |

A visitor can send three things: where they want to swim, that they want to cut, and that they are still there. Anything else in a valid frame is ignored. A frame that is longer than 125 bytes, fragmented or not masked ends the visitor's own connection.

## Its rules

- There is one cut at a time, and there are at most 8 machines. A half without people is removed after 25 s.
- Every second connection moves, in the order of address and port. The visitor who cuts is always among those who move. If necessary, the machine first disconnects one of the programs, which changes the order.
- When all 8 machines have people, a cut has to wait. The machine with the fewest people gets no more newcomers (`retire --drain`). Its people may stay as long as they like, and the cut follows when the last one has left. There is one exception: if a visitor has waited for a minute, and all people in six or more machines come from one other address, the smallest of those machines is closed.
- There are at most 72 visitors, and at most 24 from one address. A visitor who does nothing for four minutes is disconnected.
- Everything is removed 10 minutes after the last visitor. The server sleeps 75 s later, but never while virtax has a machine or somebody is logged in. The next visitor wakes it.
- The site closes after 8 hours awake in one day (UTC), or when the balance falls below $5. `SITE_HOURS` and `SITE_FLOOR` in the keeper's service change these limits.
- With `SITE_WHOLE_DAY=2027-01-03:4.5 bash site/install.sh` the site may be open all of that day (UTC). Until then it closes when the balance falls below $9.50, so that $4.50 are left for that day.

## Using it

    bash site/install.sh          on the server, again after each change
    sudo systemctl stop amoeba-site amoeba-site-door amoeba-site-programs
    bash site/remove.sh           removes it from the server
    tail -f /var/lib/amoeba-site/log.jsonl

It takes the public port 30000 of the server. While it runs it creates and removes machines by itself, so stop it before you use the server for anything else, including `make demo`.

    node site/local.mjs           takes the place of the server on your own computer, to work on the page
    node --test site/*.test.mjs
    SITE=https://... PLAYWRIGHT=/path/to/playwright-core node site/try.mjs visit

The picture above comes from the same visit with one cut, recorded:

    VIDEO=/tmp/video SIZE=960x600 SITE=... PLAYWRIGHT=... node site/try.mjs visit
    ffmpeg -ss 10.4 -t 6.8 -i VIDEO.webm -vf fps=10,scale=680:-1 -c:v libwebp -loop 0 -q:v 45 site/page.webp

`try.mjs` tests the site from outside with real browsers: one visitor, twenty at once, one who presses everything, one who loses their network, and connections that no browser makes.

## What does not work

- The browser's own connection is not the one that is divided, as described above. Over a raw TCP port it would be, but then without HTTPS, and a raw port does not wake a sleeping server.
- With people in all 8 machines a cut can wait for a long time. When twenty visitors from one address cut all the time, a guest from another address waited 75 s.
- The page counts every silence, whatever its cause. With twenty pages on one busy laptop, pauses of 1.5 to 4.7 s without a cut were seen, while on the server itself no connection was silent for 0.9 s.
- The page shows the longest pause around a cut as the browser measured it. Far from the server, messages arrive in bunches, one round trip apart (0.23 s from where this was tried). So that pause can be an ordinary one, and it can be longer or shorter than the time for which the server held all connections back.
- After a loss of the network the connection goes on, but only when TCP sends again. That took 6, 8 and 11 s after about ten seconds without a network.
- The page was never tried on a real iPhone. It was tried with WebKit without a graphics card, where it draws 7 frames a second.
- Opening the address wakes the server, also when a program does it to check a link. That costs about two minutes each time.
- It is one server. If it is stopped, if the keeper is killed, or if the first machine dies, all visitors are cut off. The page says so, connects again, and counts them.
