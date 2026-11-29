// Golden renders: the factory patches rendered offline by the browser engine, reduced to a loudness and a
// third-octave spectrum each. The native engine's tests (crates/drone-core/tests/golden.rs) render the same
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
const OUT = path.resolve(__dirname, '..', '..', 'crates', 'drone-core', 'tests', 'golden.json');

(async () => {
  const browser = await chromium.launch();
  const page = await browser.newPage();
  await page.goto('file://' + path.resolve(__dirname, '..', 'drone-box.html'));
  const names = await page.evaluate(() => FACTORY.map(p => p.name));
  const result = {rate: RATE, seconds: SECONDS, from: FROM, patches: {}};
  for (let i = 0; i < names.length; i++){
    const r = await page.evaluate(async ([i, RATE, SECONDS, FROM]) => {
      // A fresh engine on an offline context: the drone starts at time 0.
      const Real = window.AudioContext;
      window.AudioContext = function(){ const c = new OfflineAudioContext(2, RATE * SECONDS, RATE); c.resume = async () => {}; c.suspend = async () => {}; return c; };
      const p = clone(FACTORY[i]);
      for (const o of p.oscs) o.drift = 0;                 // drift is random; the native test does the same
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
      await e.play();
      clearInterval(e.driftTimer);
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
    }, [i, RATE, SECONDS, FROM]);
    result.patches[names[i]] = r;
    console.log(names[i].padEnd(18), 'rms', r.rms_db, 'dB');
  }
  await browser.close();
  fs.mkdirSync(path.dirname(OUT), {recursive: true});
  fs.writeFileSync(OUT, JSON.stringify(result, null, 1) + '\n');
  console.log('wrote', path.relative(process.cwd(), OUT));
})();
