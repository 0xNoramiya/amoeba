# A site where anybody can divide a machine

Visitors play together in a small game that runs in one virtax machine. When they have fed the machine, somebody cuts her in two, and half of them go on in the copy. The page then shows each visitor which machine they were in, which one they are in now, how long they heard nothing, and that their connection was never opened again. Nothing on it is played back.

It uses Amoeba v0.4.1 as it is, through its two commands `divide` and `retire`, and changes nothing in it.

## What is moved

    browser ==HTTPS==> boxd's proxy --TCP--> machine
             stays                   moves

The browser's own connection ends at boxd's proxy. The proxy opens one TCP connection to the machine for each WebSocket, and that is the connection Amoeba divides. The proxy is not told. The page says so too.

## Its parts

| File | Where it runs | What it may do |
|---|---|---|
| `cell.mjs`, `world.mjs`, `socket.mjs`, `web.mjs` | in the machines | everything visitors say ends here. It calls nobody |
| `door.mjs` | on the server, as a user who may do nothing | serves the page while there is no machine, and touches one file when somebody comes |
| `programs.mjs` | on the server, as a user who may do nothing | the programs that play along, shown as robots. It can only reach the machines |
| `keeper.mjs`, `rules.mjs` | on the server, with virtax's key | makes, divides and removes the machines, and lets the server sleep. It listens to nobody: it asks the machines, and takes only numbers from them |
| `front/`, `page.mjs` | | the page. `page.mjs` makes one file of it, with its drawings and typefaces in it (DynaPuff, Titan One, DM Sans and Caveat, under the licenses beside them) |
| `page.html`, `fonts/` | | the page before it. `install.sh old` brings it back |

A visitor can say three things: where they want to swim, that they want to cut, and that they are there. Everything else ends their own connection.

## Its rules

- One cut at a time, and at most 8 machines. A half without people is removed after 25 s.
- Every second connection moves, in the order of address and port. Whoever cuts is always one of those who move: one of the programs hangs up if that is needed.
- When all 8 machines have people, a cut waits. The smallest machine gets no newcomers any more (`retire --drain`), her people may stay as long as they like, and the cut follows when the last one has left. Only when one address alone holds six machines or more for a minute, and somebody from another address waits, the smallest of those is closed.
- At most 72 visitors, and 24 from one address. Who does nothing for four minutes is let go.
- 10 minutes after the last visitor everything is removed. The server sleeps 75 s later, and never while virtax has a machine or somebody is logged in. The next visitor wakes it.
- After 8 hours awake in one day (UTC), or when the balance falls below $5, it closes. `SITE_HOURS` and `SITE_FLOOR` in the keeper's service change that.
- `SITE_WHOLE_DAY=2027-01-03:4.5 bash site/install.sh` lets it be open all of that day (UTC). Until then it closes 4.5 dollars earlier, so that the money for that day is there.

## Using it

    bash site/install.sh          on the server, again after each change
    bash site/install.sh old      the same, with the page that was there before
    sudo systemctl stop amoeba-site amoeba-site-door amoeba-site-programs
    bash site/remove.sh           takes it off the server
    tail -f /var/lib/amoeba-site/log.jsonl

It takes the public port 30000 of the server. While it runs it makes and removes machines by itself, so stop it before you use the server for anything else, `make demo` included.

    node site/local.mjs           plays the server on your own computer, to work on the page
    node --test site/*.test.mjs
    SITE=https://... PLAYWRIGHT=/path/to/playwright-core node site/try.mjs visit

`try.mjs` tries it from outside with real browsers: one visitor, twenty at once, somebody who presses everything, somebody who loses their network, and connections that no browser makes.

## What does not work

- The browser's own connection is not what is divided, as said above. Over a raw TCP port it would be, but then without HTTPS, and a raw port does not wake a sleeping server.
- With people in all 8 machines a cut can wait for a long time. With twenty who cut all the time from one address, a guest from another waited 75 s.
- The page counts every silence, whatever it comes from. Pauses of 1.5 to 4.7 s without a cut were seen with twenty pages on one busy laptop, while on the server's own line no connection was silent for 0.9 s.
- The page shows the longest pause around a cut as the browser saw it. From far away messages come in bunches, one round trip apart (0.23 s from where this was tried), so that pause can be an ordinary one, and can be longer or shorter than the time for which the server held everybody back.
- After a loss of the network the connection goes on, but only when TCP tries again. That took 6, 8 and 11 s after about ten seconds without a network.
- The page in `front/` was never tried on a real iPhone. WebKit was, without a graphics card, and there it draws 7 pictures a second.
- Anybody who opens the address wakes the server, programs that look at links included. That costs about two minutes each time.
- It is one server. If it is stopped, if the keeper is killed, or if the first machine dies, everybody is cut off. The page says so, dials again, and counts them.
