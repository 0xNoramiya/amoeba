// SPDX-License-Identifier: Apache-2.0
// The data exchanged between live.js, which talks to the server, and game.js.
// Times are epoch milliseconds on one clock, including now. Positions use the
// unit disk with +y pointing down.
type MachineId = 'A' | 'B' | 'C' | 'D' | 'E' | 'F' | 'G' | 'H';
type Point = { x: number; y: number };
type Player = Point & {
  id: string;
  name: string;
  bot: boolean;
  variant?: number; // keep a stable look per player, 0–4 for bots or 1–5 for peers
  eaten: number;
};
interface World {
  machine: MachineId;
  you: Player['id'];
  capacity: number;
  eaten: number;
  players: Player[];
  stars: Array<Point & { id: number | string }>;
}
interface Machine {
  id: MachineId;
  parent: MachineId | null;
  bornAt: number;
  humans: number;
  bots: number;
  closing: boolean;
}
interface Message {
  machine: MachineId;
  number: number;
  at: number;
}
interface Gap {
  before: Message;
  after: Message;
  pauseMs: number;
  opens: number;
  missing: number;
}
interface Connection {
  openedAt: number;
  opens: number;
  missing: number;
  latest: Message[]; // oldest first, include each message, retain the last 300
  usualMs: number | null;
  lastGap: Gap | null;
  // heard: how many of them the machine reports as received. took: in how many ms. odd: how many were out of order
  burst: { at: number; sent: number; heard: number; odd: number; took: number | null } | null;
}
interface Cut {
  from: MachineId;
  to: MachineId | null; // null as long as the server has not named it
  by: string; // 'You' for a local request, 'Someone' if it isn't known
  at: number;
  slow?: boolean;
}
interface Outcome extends Cut {
  moved: boolean;
  lost: number | null; // null until the server has counted
  gate?: number; // ms, as the server measured it
  refused: boolean;
  kind?: 'disk' | 'room' | 'alone' | 'other'; // why it was refused
  why?: string; // in Amoeba's own words
  other: Player[]; // last known positions of the players in the opposite half
  edge: Gap | null; // null if refused
}
export interface Frame {
  now: number;
  phaseAt: number;
  phase:
    | 'waking'
    | 'playing'
    | 'copying'
    | 'silence' // caused by the gate if there is a cut, and by the network or the server if there is none
    | 'idle'
    | 'network' // the browser reports that there is no network
    | 'broke' // the connection broke unexpectedly
    | 'full'
    | 'crowded' // too many from one address
    | 'held' // closed to make room for others, see reason
    | 'ended' // closed on purpose, see reason
    | 'closed'
    | 'money'
    | 'late'; // no machine after 150 s
  silence: { ms: number; over: boolean } | null; // over: messages arrive again, but none from a new machine yet
  reason: string | null;
  again: boolean; // the page has called more than once
  startup: Array<{ label: string; at?: number; took?: number | null; note?: string | null; bad?: boolean }>;
  availableAt: number | null;
  world: World | null; // required during playing, copying and silence
  machines: Machine[];
  connection: Connection | null;
  cut: Cut | null; // present during copying and the silence of a cut
  waiting: { for: 'turn' | 'room'; machine: MachineId | null } | null; // a cut was asked for and has to wait
  outcome: Outcome | null; // keep until dismissed or the result display expires
  history: Outcome[]; // newest first, includes refused attempts
  idleUntil: number | null; // set while the visitor is asked whether they are still there
  closes: number | null;
  stats: { splits: number; refused: number; lost: number; since: string };
}
export type Action =
  | ({ type: 'swim' } & Point)
  | { type: 'halt' } // the keys were released
  | { type: 'split' }
  | { type: 'burst' } // 2,000 outgoing messages
  | { type: 'reconnect' }
  | { type: 'dismiss' }; // clear outcome, keep history

export function receiveFrame(frame: Frame): void;
export function sendAction(action: Action): void;
