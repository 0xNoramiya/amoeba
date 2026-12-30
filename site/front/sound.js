// SPDX-License-Identifier: Apache-2.0
// Short synthesized effects. No audio context exists until the sound button is pressed.
let audio;
export function toggleSound(onFailure) {
  if (audio) {
    audio.close().catch(() => {});
    audio = null;
    return false;
  }
  const Audio = window.AudioContext || window.webkitAudioContext;
  try {
    const ctx = (audio = new Audio());
    ctx
      .resume()
      .then(() => {
        if (ctx === audio) effect('eat');
      })
      .catch(() => {
        if (ctx !== audio) return;
        ctx.close().catch(() => {});
        audio = null;
        onFailure();
      });
    return true;
  } catch {
    audio = null;
    queueMicrotask(onFailure);
    return false;
  }
}
export function effect(kind) {
  if (!audio || document.hidden) return;
  const sweep = (from, to, length, delay = 0, level = 0.085, type = 'sine') => {
    const at = audio.currentTime + delay;
    const osc = audio.createOscillator(),
      volume = audio.createGain();
    osc.type = type;
    osc.frequency.setValueAtTime(from, at);
    osc.frequency.exponentialRampToValueAtTime(to, at + length);
    volume.gain.setValueAtTime(0, at);
    volume.gain.linearRampToValueAtTime(level, at + 0.008);
    volume.gain.exponentialRampToValueAtTime(0.0001, at + length);
    osc.connect(volume).connect(audio.destination);
    osc.start(at);
    osc.stop(at + length + 0.01);
  };
  if (kind === 'eat') sweep(440, 1250, 0.15);
  if (kind === 'ready') sweep(320, 1690, 0.46, 0.08, 0.11, 'triangle');
  if (kind === 'copying') {
    sweep(2000, 90, 0.1, 0, 0.08, 'triangle');
    sweep(1400, 100, 0.09, 0.12, 0.088, 'triangle');
  }
  if (kind === 'silence') sweep(220, 50, 0.15);
  if (kind === 'result') {
    sweep(96, 580, 0.37, 0, 0.13);
    sweep(880, 1590, 0.21, 0.19);
    sweep(610, 1170, 0.3, 0.27);
  }
  if (kind === 'error') sweep(320, 87, 0.42, 0, 0.1, 'triangle');
}
