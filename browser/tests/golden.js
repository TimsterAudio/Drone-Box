// Golden renders: the factory patches, and some Keys and expression-plate scenarios, rendered offline by the
// browser engine and reduced to a loudness and a third-octave spectrum each. Each scenario is written out with
// its result (the full patch, the notes with their frequencies, the plate offsets), so the native test can
// render exactly the same thing. The native engine's tests (crates/drone-core/tests/golden.rs) render the same
// patches and compare against these numbers, so the native Drone Box keeps the browser version's sound.
//
// Run from the repository root (writes crates/drone-core/tests/golden.json):
//   NODE_PATH="$(npm root -g)" node browser/tests/golden.js
//
// The analysis here must match `analyse()` in crates/drone-core/src/golden.rs exactly.

const fs = require('fs');
const path = require('path');
const { chromium } = require('playwright');

const RATE = 48000, SECONDS = 16, FROM = 10;      // analyse 10-16 s: past every factory patch's swell
const RUNS = 3;   // each case is rendered this many times: some (FM feedback rings) vary between runs in the browser itself
const OUT = path.resolve(__dirname, '..', '..', 'crates', 'drone-core', 'tests', 'golden.json');

(async () => {
  const browser = await chromium.launch();
  const page = await browser.newPage();
  await page.goto('file://' + path.resolve(__dirname, '..', 'drone-box.html'));
  // Scenarios: a patch (a factory patch with changes), whether the drone plays, Keys notes (strip, pressure,
  // start time) and plate offsets (engine.setExpr keys), all from time 0.
  const scenarios = await page.evaluate(() => {
    const at = name => FACTORY.findIndex(p => p.name === name);
    const list = FACTORY.map((p, i) => ({name: p.name, base: i, play: true}));
    list.push(
      {name: 'Keys: triangle', base: at('Init'), play: false,
       notes: [[0, 0.8, 0.1], [7, 0.5, 0.1]]},
      {name: 'Keys: ladder, drive, LFO', base: at('Init'), play: false,
       keys: {wave: 'sawtooth', filter: 'ladder', reso: 8, drive: 0.5, tone: 0.5, lfoFilter: 0.4, lfoLevel: 0.3, lfoRate: 3, vibrato: 0.3, lfoShape: 'triangle'},
       notes: [[4, 0.9, 0.1], [9, 0.3, 0.1], [12, 0.6, 0.1]]},
      {name: 'Keys: mono band-pass', base: at('Init'), play: false,
       keys: {wave: 'square', filter: 'bandpass', reso: 3, voices: 1, pressure: 'tone', glide: 0.5, drive: 0.3},
       notes: [[0, 0.7, 0.1], [7, 0.7, 2.0]]},
      {name: 'Keys: high-pass over the drone', base: at('Tanpura Fifths'), play: true,
       keys: {wave: 'warm', filter: 'highpass', tone: 0.4, reso: 0.7, pressure: 'level', pan: 0.5, octave: 3},
       notes: [[3, 0.6, 0.1], [10, 0.9, 0.1]]},
      {name: 'Plates: Tanpura', base: at('Tanpura Fifths'), play: true,
       expr: {'o0.fold': 0.5, 'o1.level': 0.3, 'o2.fm': 1.2, 'o3.det': 20, 'o4.pan': -0.6, 'o5.level': 0.5,
              'f.cut': 1500, 'f.res': 3, 'sp.dly': 0.4, 'sp.rev': 0.5, 'sp.dry': -0.3, 'sp.fb': 0.2}},
      {name: 'Plates: ladder', base: at('Folded Fifths'), play: true,
       expr: {'f.cut': 1800, 'f.lres': 0.3, 'o5.level': 0.6, 'o0.det': -30}});
    return list.map(sc => {
      const p = clone(FACTORY[sc.base]);
      if (sc.keys) Object.assign(p.keys, sc.keys);
      for (const o of p.oscs) o.drift = 0;            // drift is random
      const q = normalize(p);
      return {...sc, patch: q, notes: (sc.notes || []).map(([idx, pr, t]) => ({hz: keyHz(q, idx), p: pr, at: t}))};
    });
  });
  const result = {rate: RATE, seconds: SECONDS, from: FROM, patches: {}, scenarios: []};
  for (const sc of scenarios){
    const runs = [];
    for (let run = 0; run < RUNS; run++) runs.push(await page.evaluate(async ([sc, RATE, SECONDS, FROM]) => {
      // A fresh engine on an offline context, from time 0.
      const Real = window.AudioContext;
      window.AudioContext = function(){ const c = new OfflineAudioContext(2, RATE * SECONDS, RATE); c.resume = async () => {}; c.suspend = async () => {}; return c; };
      const p = clone(sc.patch);
      // Repeatable renders: oscillators start at phase 0, and the reverb's impulse comes from a seeded
      // generator (mulberry32, seed 1), which the native test uses too. Only the noise stays random.
      const dsp = document.getElementById('dsp-worklet').textContent.replace('this.phase = Math.random();', 'this.phase = 0;');
      let a = 1;
      const seeded = () => { a = a + 0x6D2B79F5 | 0; let t = Math.imul(a ^ a >>> 15, 1 | a); t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t; return ((t ^ t >>> 14) >>> 0) / 4294967296; };
      const realRandom = Math.random;
      Math.random = seeded;
      const e = new Engine(p, dsp);
      await e.init();
      Math.random = realRandom;
      if (sc.expr) e.setExpr(Object.fromEntries(Object.entries(sc.expr).map(([k, v]) => [k, {v, tc: 0.05}])));
      if (sc.play) await e.play();
      clearInterval(e.driftTimer);
      sc.notes.forEach((n, i) => e.keyOn('n' + i, n.hz, n.p, n.at));
      window.AudioContext = Real;
      const buf = await e.ctx.startRendering();
      const ch = [buf.getChannelData(0), buf.getChannelData(1)];
      // ---- analysis (keep in step with golden.rs) ----
      const N = 8192, HOP = 4096, start = FROM * RATE, end = SECONDS * RATE;
      const win = Float64Array.from({length: N}, (_, k) => 0.5 - 0.5 * Math.cos(2 * Math.PI * k / N));
      const fft = (re, im) => {                            // in-place radix-2
        const n = re.length;
        for (let i = 1, j = 0; i < n; i++){
          let bit = n >> 1; for (; j & bit; bit >>= 1) j ^= bit; j ^= bit;
          if (i < j){ [re[i], re[j]] = [re[j], re[i]]; [im[i], im[j]] = [im[j], im[i]]; }
        }
        for (let len = 2; len <= n; len <<= 1){
          const a = -2 * Math.PI / len, wr = Math.cos(a), wi = Math.sin(a);
          for (let i = 0; i < n; i += len){
            let cr = 1, ci = 0;
            for (let k = 0; k < len / 2; k++){
              const ur = re[i + k], ui = im[i + k];
              const vr = re[i + k + len / 2] * cr - im[i + k + len / 2] * ci, vi = re[i + k + len / 2] * ci + im[i + k + len / 2] * cr;
              re[i + k] = ur + vr; im[i + k] = ui + vi; re[i + k + len / 2] = ur - vr; im[i + k + len / 2] = ui - vi;
              const t = cr * wr - ci * wi; ci = cr * wi + ci * wr; cr = t;
            }
          }
        }
      };
      const power = new Float64Array(N / 2);
      let frames = 0, sq = 0;
      for (let s = start; s < end; s++) sq += ch[0][s] ** 2 + ch[1][s] ** 2;
      for (let s = start; s + N <= end; s += HOP){
        for (const c of ch){
          const re = new Float64Array(N), im = new Float64Array(N);
          for (let k = 0; k < N; k++) re[k] = c[s + k] * win[k];
          fft(re, im);
          for (let k = 0; k < N / 2; k++) power[k] += re[k] ** 2 + im[k] ** 2;
        }
        frames++;
      }
      const bands = [];
      for (let b = 0; b < 27; b++){                        // 40 Hz .. 16 kHz in thirds of an octave
        const fc = 40 * Math.pow(2, b / 3), lo = fc * Math.pow(2, -1 / 6), hi = fc * Math.pow(2, 1 / 6);
        let sum = 0;
        for (let k = 1; k < N / 2; k++){ const f = k * RATE / N; if (f >= lo && f < hi) sum += power[k]; }
        bands.push(+(10 * Math.log10(sum / (frames * 2) + 1e-20)).toFixed(2));
      }
      return {rms_db: +(10 * Math.log10(sq / (2 * (end - start)) + 1e-20)).toFixed(2), bands_db: bands};
    }, [sc, RATE, SECONDS, FROM]));
    // The mean of the runs, and how far apart they were (the native test allows that much more).
    const mean = xs => +(xs.reduce((a, b) => a + b, 0) / xs.length).toFixed(2);
    const spread = xs => +(Math.max(...xs) - Math.min(...xs)).toFixed(2);
    const r = {rms_db: mean(runs.map(x => x.rms_db)), rms_spread: spread(runs.map(x => x.rms_db)),
               bands_db: runs[0].bands_db.map((_, b) => mean(runs.map(x => x.bands_db[b]))),
               bands_spread: runs[0].bands_db.map((_, b) => spread(runs.map(x => x.bands_db[b])))};
    if (sc.notes.length || sc.expr || !sc.play) result.scenarios.push({name: sc.name, play: sc.play, patch: sc.patch, notes: sc.notes, expr: sc.expr || {}, ...r});
    else result.patches[sc.name] = r;
    console.log(sc.name.padEnd(32), 'rms', r.rms_db, 'dB');
  }
  await browser.close();
  fs.mkdirSync(path.dirname(OUT), {recursive: true});
  fs.writeFileSync(OUT, JSON.stringify(result, null, 1) + '\n');
  console.log('wrote', path.relative(process.cwd(), OUT));
})();
