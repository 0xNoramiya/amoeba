// SPDX-License-Identifier: Apache-2.0
// node --test demo/arena/world.test.js
import assert from 'node:assert';
import { test } from 'node:test';
import { ACROSS, First, Half, REACH, SIZE, World, colourOf, idOf, move, nameOf } from './world.js';

let seed = 1;
const dice = (most) => {
  seed = (seed * 48271) % 2147483647;
  return seed % most;
};
const copy = (it) => {
  if (Buffer.isBuffer(it)) return Buffer.from(it);
  if (it instanceof Map) return new Map([...it].map(([key, value]) => [key, copy(value)]));
  if (it instanceof Set) return new Set(it);
  if (Array.isArray(it)) return it.map(copy);
  return it && typeof it === 'object'
    ? Object.assign(
        Object.create(Object.getPrototypeOf(it)),
        Object.fromEntries(Object.entries(it).map(([key, value]) => [key, copy(value)])),
      )
    : it;
};
const id = (nth) => idOf('10.64.0.9', 20000 + nth);

// Counts every paint in a world, whether it changes the tile or not.
const { paint } = World.prototype;
World.prototype.paint = function (tile, colour) {
  this.paints = (this.paints ?? 0) + 1;
  paint.call(this, tile, colour);
};

/** The machines of a family, with connections between them that can break. A tick is 33 ms. */
class Family {
  now = 0;
  gone = [];
  bytes = 0;
  halves = [];
  constructor(limits) {
    this.half = new Half();
    this.first = new First(this.half, limits);
  }

  joins(half) {
    half.linked = false;
    for (let whole = false; ; whole = true) {
      const { bytes, whole: was } = this.first.welcome(half.hello(), this.now, whole);
      half.whole = was;
      if (half.welcome(bytes)) break;
      assert.ok(!was, 'the whole world is not the world');
    }
    half.linked = true;
    if (!this.halves.includes(half)) this.halves.push(half);
  }

  tick(times = 1) {
    for (; times > 0; times--) {
      this.now += 33;
      const { bytes, gone } = this.first.compose(this.now);
      this.gone.push(...gone.map(nameOf));
      for (const half of [this.half, ...this.halves]) {
        if (half !== this.half) {
          if (!half.linked) {
            move(half.mine, half.world);
            continue;
          }
          half.hear(bytes);
          this.bytes += bytes.length;
        }
        move(half.mine, half.world);
        const part = half.part();
        if (half.late) half.late.push(part);
        else this.first.take(half.number, part, this.now);
      }
      const ids = [...this.half.world.halves.values()].flatMap((players) =>
        Array.from({ length: players.length / 14 }, (_, at) => players.readUIntBE(14 * at, 6)),
      );
      assert.equal(new Set(ids).size, ids.length, 'somebody is there twice');
    }
  }

  /** Returns a copy of `mother` that has these callers. The mother learns of the division `late` ticks later. */
  divide(mother, callers, late = 0) {
    const daughter = copy(mother),
      first = mother === this.half && copy(this.first);
    this.tick(late);
    daughter.born(first);
    mother.handOver(callers);
    daughter.handOver([...daughter.mine.keys()].filter((it) => !callers.includes(it)));
    return daughter;
  }

  same(what) {
    for (const half of this.halves)
      if (half.linked) assert.equal(half.world.hash, this.half.world.hash, what ?? 'the same tick, and another world');
  }
}
const enter = (half, nth, x = dice(SIZE), y = dice(SIZE), heading = dice(65536)) =>
  half.enter(id(nth), { x, y, heading });
const places = ({ halves }) =>
  [...halves.values()]
    .flatMap((players) =>
      Array.from({ length: players.length / 14 }, (_, at) => players.subarray(14 * at, 14 * at + 12).toString('hex')),
    )
    .sort();

test('a name is an address and a port, and back', () => {
  for (const name of ['10.64.0.9:20000', '255.255.255.255:65535', '1.2.3.4:1'])
    assert.equal(nameOf(idOf(...name.split(':').map((it, at) => (at ? Number(it) : it)))), name);
});

test('four halves make the world that one machine makes, tick for tick', () => {
  const one = new Family(),
    four = new Family();
  for (let nth = 0; nth < 400; nth++) {
    const at = [dice(8000), dice(8000), dice(65536)];
    enter(one.half, nth, ...at);
    enter(four.half, nth, ...at);
  }
  one.tick(3);
  four.tick(3);
  for (const part of [2, 4, 4]) {
    const mother = four.halves[0] && part === 4 && four.halves.length === 1 ? four.half : (four.halves[0] ?? four.half);
    four.joins(
      four.divide(
        mother,
        [...mother.mine.keys()].filter((_, at) => at % 2),
      ),
    );
  }
  assert.deepEqual(
    [four.half, ...four.halves].map(({ mine }) => mine.size),
    [100, 100, 100, 100],
  );
  for (let tick = 0; tick < 300; tick++) {
    const nth = dice(400),
      turned = dice(65536);
    for (const half of [one.half, four.half, ...four.halves]) half.turn(id(nth), turned);
    one.tick();
    four.tick();
    four.same();
    if (tick > 1) assert.deepEqual(places(four.half.world), places(one.half.world), `tick ${tick}`);
  }
  assert.deepEqual(four.gone, []);
});

test('two players in different halves who touch bounce off each other', () => {
  const all = new Family();
  enter(all.half, 1, 30000, 30000, 0);
  enter(all.half, 2, 30000 + 4 * 360, 30000, 32768);
  all.tick();
  all.joins(all.divide(all.half, [id(2)]));
  all.tick(8);
  const [left, right] = [all.half.mine.get(id(1)), all.halves[0].mine.get(id(2))];
  assert.deepEqual([left.heading, right.heading], [32768, 0]);
  assert.ok(right.x - left.x > REACH, 'they went through each other');
});

test('two who paint one tile at the same moment in different halves: everybody sees the same one of them', () => {
  for (const tile of [6, 7]) {
    const all = new Family();
    enter(all.half, 1);
    enter(all.half, 2);
    all.tick();
    all.joins(all.divide(all.half, [id(2)]));
    all.tick(2);
    all.half.paint(id(1), tile);
    all.halves[0].paint(id(2), tile);
    for (let more = 0; more < 5; more++) {
      all.tick();
      all.same();
    }
    const { tiles, score, open } = all.half.world;
    assert.ok([1, 2].map(id).map(colourOf).includes(tiles[tile]));
    assert.deepEqual([score.reduce((sum, it) => sum + it), open.size], [2, 0], 'each paint is done once');
  }
});

/** Checks that every paint was done exactly once. All players paint tiles of their own, so that each paint shows. */
const painted = (all, each, players = 40) => {
  const { tiles, paints, open } = all.half.world;
  const wrong = Array.from({ length: players * each }, (_, tile) => tile).filter(
    (tile) => tiles[tile] !== colourOf(id(Math.floor(tile / each))),
  );
  assert.deepEqual([wrong, paints, open.size], [[], players * each, 0]);
};

test('a daughter hears what happened since her birth, and nothing that both halves heard is done twice', () => {
  const all = new Family(),
    done = Array(40).fill(0),
    halves = () => [all.half, ...all.halves];
  const paints = (half, nth) => half.paint(id(nth), 50 * nth + done[nth]);
  for (let nth = 0; nth < 40; nth++) enter(all.half, nth);
  all.tick();
  const round = (some = halves()) => {
    for (let nth = 0; nth < 40; nth++) {
      if (done[nth] === 50) continue;
      const half = some.filter(({ mine }) => mine.has(id(nth)));
      half.forEach((it) => paints(it, nth));
      if (half.length) done[nth]++;
    }
  };
  for (let division = 0; division < 3; division++) {
    round();
    all.tick();
    round();
    const mother = halves()[division % halves().length],
      theirs = [...mother.mine.keys()].filter((_, at) => at % 2),
      nths = theirs.map((it) => (it % 65536) - 20000);
    // The machine is copied with unread messages of callers in its kernel, and both halves read them. The mother puts
    // them in a tick before it knows which half their callers belong to.
    const daughter = copy(mother);
    for (const nth of [...mother.mine.keys()].map((it) => (it % 65536) - 20000)) {
      paints(mother, nth);
      paints(daughter, nth);
      done[nth]++;
    }
    all.tick(3);
    daughter.born();
    for (const nth of nths) {
      paints(daughter, nth);
      paints(mother, nth);
      done[nth]++;
    }
    mother.handOver(theirs);
    daughter.handOver([...daughter.mine.keys()].filter((it) => !theirs.includes(it)));
    // The daughter plays on by itself for a while.
    for (let gap = 0; gap < 5; gap++) {
      round([...halves(), daughter]);
      move(daughter.mine, daughter.world);
      all.tick();
      assert.equal(all.half.world.many, 40, 'somebody is gone');
    }
    all.joins(daughter);
    assert.equal(daughter.whole, false, 'the changes were enough');
    all.tick(3);
    all.same();
  }
  while (done.some((it) => it < 50)) {
    round();
    all.tick();
    all.same();
  }
  all.tick(3);
  all.same();
  painted(all, 50);
  assert.deepEqual(
    [all.gone, all.half.world.many, [all.half, ...all.halves].map(({ mine }) => mine.size)],
    [[], 40, [20, 10, 5, 5]],
  );
});

test('a daughter who comes too late gets the whole world, and so does one who went on by herself', () => {
  const all = new Family({ keep: 10 });
  for (let nth = 0; nth < 40; nth++) enter(all.half, nth);
  all.tick();
  all.half.paint(id(3), 77);
  all.tick();
  const late = all.divide(all.half, [1, 3, 5].map(id), 0);
  all.half.paint(id(2), 78);
  all.tick(20);
  all.joins(late);
  assert.equal(late.whole, true);
  all.tick(2);
  all.same();
  const astray = copy(all.half),
    hers = new First(astray);
  hers.halves = copy(all.first.halves);
  hers.halves.delete(late.number);
  hers.compose(all.now);
  all.tick();
  astray.born();
  assert.equal(astray.world.tick, all.half.world.tick);
  all.half.handOver([2, 4].map(id));
  astray.handOver([...astray.mine.keys()].filter((it) => ![2, 4].map(id).includes(it)));
  all.joins(astray);
  assert.equal(astray.whole, true);
  all.tick(2);
  all.same();
  assert.deepEqual(
    [all.half.world.tiles[77], all.half.world.tiles[78], all.gone],
    [colourOf(id(3)), colourOf(id(2)), []],
  );
});

test('a copy of the first machine who made ticks by herself goes back to the last one that both have', () => {
  for (const alone of [1, 4, 85]) {
    const all = new Family(),
      done = Array(20).fill(0);
    for (let nth = 0; nth < 20; nth++) enter(all.half, nth);
    all.tick(150);
    const paints = (half, nth) => half.paint(id(nth), 50 * nth + done[nth]),
      round = (...halves) => {
        for (let nth = 0; nth < 20; nth++) {
          for (const half of halves) if (half.mine.has(id(nth))) paints(half, nth);
          done[nth]++;
        }
      };
    round(all.half);
    all.tick();
    round(all.half);
    const half = copy(all.half),
      hers = new First(half),
      theirs = [1, 3, 5].map(id);
    Object.assign(hers, copy({ ...all.first, half: null }), { half });
    // Both read the same messages, and both put them in a tick with the same number.
    round(all.half, half);
    for (let tick = 0; tick < alone; tick++) {
      hers.compose(all.now);
      move(half.mine, half.world);
      hers.take(0, half.part(), all.now);
    }
    assert.equal(half.world.tick, (all.half.world.tick + alone) >>> 0);
    all.tick(3);
    half.born(hers);
    all.half.handOver(theirs);
    half.handOver([...half.mine.keys()].filter((it) => !theirs.includes(it)));
    round(all.half, half);
    all.tick(2);
    all.joins(half);
    assert.equal(half.whole, false, `after ${alone} ticks`);
    all.tick(3);
    all.same();
    while (done.some((it) => it < 50)) {
      round(all.half, half);
      all.tick();
      all.same();
    }
    all.tick(3);
    all.same();
    painted(all, 50, 20);
    assert.deepEqual([all.gone, all.half.world.many], [[], 20]);
  }
});

test('while a call between two halves is broken they play on, and afterwards nothing is lost or done twice', () => {
  const all = new Family(),
    done = Array(40).fill(0);
  for (let nth = 0; nth < 40; nth++) enter(all.half, nth);
  all.tick();
  all.joins(
    all.divide(
      all.half,
      Array.from({ length: 20 }, (_, at) => id(2 * at)),
    ),
  );
  all.tick(2);
  const [her] = all.halves;
  const round = () => {
    for (let nth = 0; nth < 40; nth++)
      if (done[nth] < 50) [all.half, her].find(({ mine }) => mine.has(id(nth))).paint(id(nth), 50 * nth + done[nth]++);
  };
  for (let breaks = 0; breaks < 6; breaks++) {
    round();
    all.tick();
    round();
    // What was in transit is lost: the daughter's part for the first machine, or a tick for the daughter.
    if (breaks % 2) {
      move(her.mine, her.world);
      her.part();
    }
    her.linked = false;
    all.tick();
    const hers = () => places({ halves: new Map([[her.number, all.half.world.halves.get(her.number)]]) }),
      before = hers();
    for (let gap = 0; gap < 5; gap++) {
      round();
      all.tick();
    }
    assert.deepEqual([hers(), before.length], [before, 20], 'her players stand still, and are there');
    all.joins(her);
    assert.equal(her.whole, false);
    all.tick(3);
    all.same();
  }
  while (done.some((it) => it < 50)) {
    round();
    all.tick();
  }
  all.tick(3);
  all.same();
  painted(all, 50);
  assert.deepEqual([all.gone, all.half.world.many], [[], 40]);
});

test('when a daughter is gone her players are too, and the others do what was asked of her', () => {
  const all = new Family({ goneAfter: 1000 });
  for (let nth = 0; nth < 40; nth++) enter(all.half, nth);
  all.tick();
  all.joins(all.divide(all.half, [1, 2, 3].map(id)));
  all.joins(all.divide(all.half, [4, 5, 6].map(id)));
  all.tick(2);
  const [her, other] = all.halves,
    tile = her.world.owners.indexOf(her.number) + 3 * her.world.owners.length;
  assert.equal(all.half.world.ownerOf(tile), her.number);
  her.linked = false;
  all.half.paint(id(7), tile);
  all.tick(5);
  assert.deepEqual([all.half.world.tiles[tile], all.half.world.open.size, all.gone], [0, 1, []]);
  all.tick(40);
  all.same();
  assert.deepEqual(
    [all.half.world.tiles[tile], all.half.world.open.size, all.half.world.many, all.gone.sort()],
    [colourOf(id(7)), 0, 37, [1, 2, 3].map((nth) => nameOf(id(nth)))],
  );
  // Only the connection was broken. The daughter comes back as a new half, together with its players.
  her.paint(id(1), 5);
  all.joins(her);
  all.tick(3);
  all.same();
  assert.deepEqual([all.half.world.many, all.half.world.tiles[5]], [40, colourOf(id(1))]);
  assert.equal(other.world.owners.length, 3);
});

test("what a half orders is carried out once, if her words come late and even if the tile is somebody else's by then", () => {
  const all = new Family();
  for (let nth = 0; nth < 9; nth++) enter(all.half, nth);
  all.tick();
  all.joins(all.divide(all.half, [1, 2, 3].map(id)));
  all.tick(2);
  // The daughter owns this tile while there are two halves, but not when there are three.
  const [her] = all.halves,
    tile = 3;
  all.half.paint(id(8), 5);
  her.late = [];
  all.tick(4);
  for (const part of her.late.splice(0)) all.first.take(her.number, part, all.now);
  her.late = null;
  all.tick(3);
  all.same();
  assert.deepEqual([all.half.world.tiles[5], all.half.world.paints], [colourOf(id(8)), 1]);
  all.half.world.paints = 0;
  all.half.paint(id(8), tile);
  her.paint(id(1), 9);
  her.late = [];
  all.tick(2);
  all.joins(all.divide(all.half, [4, 5].map(id)));
  all.tick(3);
  assert.deepEqual([all.half.world.ownerOf(tile), all.half.world.ownerOf(9), all.half.world.open.size], [0, 0, 0]);
  for (const part of her.late.splice(0)) all.first.take(her.number, part, all.now);
  her.late = null;
  all.tick(3);
  all.same();
  assert.deepEqual(
    [all.half.world.tiles[tile], all.half.world.tiles[9], all.half.world.paints],
    [colourOf(id(8)), colourOf(id(1)), 2],
  );
});

test('a player who leaves is announced once, wherever and whenever they do', () => {
  const all = new Family({ strayFor: 1000 });
  for (let nth = 0; nth < 10; nth++) enter(all.half, nth);
  all.tick();
  const her = all.divide(all.half, [1, 2, 3, 4].map(id));
  her.leave(id(1));
  all.tick(3);
  all.joins(her);
  all.tick(2);
  her.leave(id(2));
  all.half.leave(id(9));
  all.tick(3);
  all.same();
  assert.deepEqual(
    all.gone.splice(0).sort(),
    [1, 2, 9].map((nth) => nameOf(id(nth))),
  );
  // The message about this is lost with the connection, and so is the one that the daughter has divided.
  her.leave(id(3));
  her.handOver([id(4)]);
  her.part();
  her.linked = false;
  all.tick(3);
  all.joins(her);
  all.tick(2);
  all.same();
  assert.deepEqual([all.gone.splice(0), all.first.strays.size], [[nameOf(id(3))], 1]);
  all.tick(40);
  assert.deepEqual(all.gone.splice(0), [nameOf(id(4))]);
  // A daughter that never joins: its players belong to no half, and are announced as gone in the end.
  all.divide(all.half, [5, 6].map(id));
  all.tick(10);
  assert.deepEqual([all.gone.length, all.half.world.many], [0, 5]);
  all.tick(40);
  assert.deepEqual([all.gone.sort(), all.half.world.many], [[5, 6].map((nth) => nameOf(id(nth))), 3]);
});

test('a half that has not noticed yet whom she has lost takes nobody back', () => {
  const all = new Family();
  for (let nth = 0; nth < 10; nth++) enter(all.half, nth);
  all.tick();
  const her = copy(all.half);
  her.born();
  her.handOver([...her.mine.keys()].filter((it) => it !== id(1)));
  all.joins(her);
  all.tick(3);
  all.same();
  assert.equal(all.half.world.many, 10);
  all.half.handOver([id(1)]);
  all.tick(3);
  all.same();
  assert.deepEqual(
    [all.half.world.many, all.gone, all.first.strays.size, all.first.halves.get(0).lost.size],
    [10, [], 0, 0],
  );
});

test('the last tile and a player at the edge fit', () => {
  const all = new Family();
  enter(all.half, 1, SIZE - 1, 0, 65535);
  all.half.paint(id(1), ACROSS * ACROSS - 1);
  all.half.paint(id(1), ACROSS * ACROSS);
  all.tick(50);
  assert.equal(
    all.half.world.score.reduce((sum, it) => sum + it),
    1,
  );
});
