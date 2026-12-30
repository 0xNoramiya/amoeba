// SPDX-License-Identifier: Apache-2.0
// The texts for a visitor who is in no machine: a heading, a sentence and the label of the button.
export const instructions = {
  network: [
    'Your network went away',
    'Your connection to the machine closed. Rejoin when you’re back online.',
    'Reconnect',
  ],
  broke: [
    'Your connection broke',
    'No split was meant to do this. If your own network is fine, it’s our fault. We’ll dial again in a moment.',
    'Reconnect',
  ],
  idle: ['You were idle', 'The machine freed up your place while you were away.', 'Join again'],
  closed: ['Closed for today', 'The server opens again', 'Try again'],
  money: ['Closed for now', 'The money for this server is used up.', 'Try again'],
  full: ['No room right now', 'Every place is taken. Try again in a minute.', 'Try again'],
  crowded: ['No room right now', 'There are as many visitors from your address as there can be at once.', 'Try again'],
  ended: ['That’s it for now', 'Your connection was ended on purpose.', 'Try again'],
  held: ['Your machine was closed', 'Your connection was ended on purpose.', 'Join again'],
  late: ['This is taking too long', 'There’s still no machine after two and a half minutes.', 'Try again'],
};
// The texts for a refused division, by the kind of reason that Amoeba gave.
const refusals = {
  disk: ['The disk was too slow.', 'Amoeba skipped the split. Nobody moved.'],
  room: ['The server is out of room.', 'Amoeba skipped the split. Nobody moved.'],
  alone: ['You need company.', 'Someone has to stay and someone has to go. Nobody moved.'],
  other: ['The split was called off.', 'Something wasn’t as it should be. Nobody moved.'],
};
export const refusal = (o) => refusals[o.kind] || refusals.other;
