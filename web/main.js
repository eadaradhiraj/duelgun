import init, { GameEngine } from './pkg/gunduel.js';

let engine = null;
let wasmReady = false;
let running = false;
let currentMode = 'ai';
let bestOf = 5;
let selectedMap = 'courtyard';
let radarBlocks = [];
let lastFreezeTick = -1;
let lastRoundIdx = 1;
let scoreboardOpen = false;

// WebRTC state
let pc = null;
let dc = null;
let dcReliable = null;
let lastNetSend = 0;
let lastPingSend = 0;
let lastRttMs = 0;
let peerDisconnected = false;

// Input state
const keys = new Set();
let mouseFire = false;
let mouseAds = false;
let yaw = Math.PI;
let pitch = 0;
let pendingSlot = 0;
let pendingThrow = false;
let pendingReload = false;

// FPS tracking
let fpsFrames = 0;
let fpsTimer = 0;
let lastFps = 60;

// WebAudio context
let audioCtx = null;
function ensureAudio() {
  if (!audioCtx) {
    audioCtx = new (window.AudioContext || window.webkitAudioContext)();
  }
  if (audioCtx.state === 'suspended') {
    audioCtx.resume();
  }
}

function playGunshot(weaponId, local) {
  if (!audioCtx) return;
  const now = audioCtx.currentTime;
  const vol = local ? 0.28 : 0.14;

  // Noise burst
  const dur = weaponId === 3 ? 0.24 : 0.12;
  const bufSize = Math.floor(audioCtx.sampleRate * dur);
  const buf = audioCtx.createBuffer(1, bufSize, audioCtx.sampleRate);
  const data = buf.getChannelData(0);
  for (let i = 0; i < bufSize; i++) {
    data[i] = (Math.random() * 2 - 1) * Math.exp(-i / (bufSize * 0.26));
  }
  const noise = audioCtx.createBufferSource();
  noise.buffer = buf;

  const filter = audioCtx.createBiquadFilter();
  filter.type = 'lowpass';
  filter.frequency.value = weaponId === 1 || weaponId === 6 ? 2700 : weaponId === 2 ? 1500 : 1850;

  const gain = audioCtx.createGain();
  gain.gain.setValueAtTime(vol, now);
  gain.gain.exponentialRampToValueAtTime(0.001, now + dur);

  noise.connect(filter);
  filter.connect(gain);
  gain.connect(audioCtx.destination);
  noise.start(now);

  // Low punch
  const osc = audioCtx.createOscillator();
  const og = audioCtx.createGain();
  osc.type = 'triangle';
  osc.frequency.setValueAtTime(weaponId === 2 || weaponId === 3 ? 130 : 175, now);
  osc.frequency.exponentialRampToValueAtTime(40, now + 0.085);
  og.gain.setValueAtTime(vol * 0.9, now);
  og.gain.exponentialRampToValueAtTime(0.001, now + 0.095);
  osc.connect(og);
  og.connect(audioCtx.destination);
  osc.start(now);
  osc.stop(now + 0.095);
}

function playTone(freq, dur, vol = 0.16, type = 'sine') {
  if (!audioCtx) return;
  const now = audioCtx.currentTime;
  const osc = audioCtx.createOscillator();
  const g = audioCtx.createGain();
  osc.type = type;
  osc.frequency.setValueAtTime(freq, now);
  g.gain.setValueAtTime(vol, now);
  g.gain.exponentialRampToValueAtTime(0.001, now + dur);
  osc.connect(g);
  g.connect(audioCtx.destination);
  osc.start(now);
  osc.stop(now + dur);
}

function handleAudioEvents(events) {
  if (!events || !events.length) return;
  for (const ev of events) {
    if (ev.Gunshot) {
      playGunshot(ev.Gunshot.weapon_id, ev.Gunshot.local);
    } else if (ev === 'Reload') {
      playTone(460, 0.06, 0.12, 'square');
      setTimeout(() => playTone(620, 0.05, 0.10, 'square'), 110);
    } else if (ev.HitMarker) {
      playTone(ev.HitMarker.headshot ? 1520 : 940, 0.075, 0.24, 'triangle');
      if (ev.HitMarker.headshot) {
        setTimeout(() => playTone(1960, 0.08, 0.18, 'sine'), 40);
      }
    } else if (ev === 'Explosion') {
      playGunshot(3, true);
      playTone(62, 0.48, 0.36, 'sawtooth');
    } else if (ev.Flashbang) {
      playTone(3400, 1.4 * ev.Flashbang.intensity, 0.18 * ev.Flashbang.intensity, 'sine');
    } else if (ev === 'RoundStart') {
      playTone(660, 0.12, 0.15, 'square');
      setTimeout(() => playTone(880, 0.18, 0.14, 'square'), 100);
    } else if (ev.RoundEnd) {
      playTone(ev.RoundEnd.won ? 880 : 280, 0.28, 0.18, 'square');
    }
  }
}

// DOM Elements
const lobbyEl = document.getElementById('lobby');
const gameContainer = document.getElementById('game-container');
const canvas = document.getElementById('game-canvas');
const radarCanvas = document.getElementById('radar-canvas');
const radarCtx = radarCanvas.getContext('2d');

const bestOfInput = document.getElementById('best-of-input');
document.querySelectorAll('.bo-btn').forEach((btn) => {
  btn.addEventListener('click', () => {
    document.querySelectorAll('.bo-btn').forEach((b) => b.classList.remove('active'));
    btn.classList.add('active');
    bestOf = parseInt(btn.dataset.bo, 10);
    bestOfInput.value = bestOf;
  });
});

bestOfInput.addEventListener('change', () => {
  let v = parseInt(bestOfInput.value, 10) || 5;
  v = Math.max(1, Math.min(15, v));
  if (v % 2 === 0) v += 1;
  if (v > 15) v = 15;
  bestOf = v;
  bestOfInput.value = v;
  document.querySelectorAll('.bo-btn').forEach((b) => {
    b.classList.toggle('active', parseInt(b.dataset.bo, 10) === v);
  });
});

document.querySelectorAll('.map-btn').forEach((btn) => {
  btn.addEventListener('click', () => {
    document.querySelectorAll('.map-btn').forEach((b) => b.classList.remove('active'));
    btn.classList.add('active');
    selectedMap = btn.dataset.map;
  });
});

function shortWeapon(name) {
  return name.split(' ')[0];
}

async function startMatch(mode, bo = bestOf, aiDiff = 'medium') {
  ensureAudio();
  if (!wasmReady) {
    await init();
    wasmReady = true;
  }
  currentMode = mode;
  bestOf = bo;
  yaw = mode === 'guest' ? 0.0 : Math.PI;
  pitch = 0.0;
  lastFreezeTick = -1;
  lastRoundIdx = 1;
  peerDisconnected = false;
  lastRttMs = 0;
  document.getElementById('rtt-badge').textContent = '-- ms';
  document.getElementById('rtt-badge').classList.toggle('hidden', mode !== 'host' && mode !== 'guest');
  document.getElementById('round-meta').textContent =
    mode === 'practice' ? 'SOLO RANGE' : `ROUND 1 • BO${bo}`;
  document.getElementById('score-you').textContent = '0';
  document.getElementById('score-opp').textContent = '0';
  document.getElementById('zone-pill').textContent = 'BORDER PHASE 1 • 0:35';
  document.getElementById('killfeed').replaceChildren();
  document.getElementById('center-banner').classList.add('hidden');
  document.getElementById('zone-warn').classList.add('hidden');
  document.getElementById('stealth-badge').classList.add('hidden');
  document.getElementById('zone-vignette').classList.remove('active');
  document.getElementById('bush-vignette').classList.remove('active');
  document.getElementById('flash-overlay').style.opacity = '0';

  resizeCanvas();
  engine = new GameEngine('game-canvas', mode, bo, aiDiff, selectedMap);
  try {
    radarBlocks = JSON.parse(engine.get_radar_map());
  } catch {
    radarBlocks = [];
  }

  lobbyEl.classList.add('hidden');
  gameContainer.classList.remove('hidden');
  document.getElementById('match-end-modal').classList.add('hidden');

  if (!running) {
    running = true;
    lastTime = performance.now();
    requestAnimationFrame(loop);
  }
}

function resizeCanvas() {
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  canvas.width = Math.floor(window.innerWidth * dpr);
  canvas.height = Math.floor(window.innerHeight * dpr);
}
window.addEventListener('resize', resizeCanvas);

// Mode buttons
document.getElementById('btn-vs-ai').addEventListener('click', () => {
  const diff = document.getElementById('ai-diff').value;
  startMatch('ai', bestOf, diff);
});

document.getElementById('btn-practice').addEventListener('click', () => {
  startMatch('practice', bestOf, 'medium');
});

function doRematchLocal() {
  if (!engine) return;
  engine.restart_match();
  yaw = currentMode === 'guest' ? 0.0 : Math.PI;
  pitch = 0.0;
  lastFreezeTick = -1;
  lastRoundIdx = 1;
  document.getElementById('match-end-modal').classList.add('hidden');
  canvas.requestPointerLock();
}

function closePeer() {
  if (dc) {
    try { dc.close(); } catch {}
    dc = null;
  }
  if (dcReliable) {
    try { dcReliable.close(); } catch {}
    dcReliable = null;
  }
  if (pc) {
    try { pc.close(); } catch {}
    pc = null;
  }
}

document.getElementById('btn-rematch').addEventListener('click', () => {
  doRematchLocal();
  if (dcReliable && dcReliable.readyState === 'open') {
    dcReliable.send(JSON.stringify({ type: 'rematch' }));
  }
});

document.getElementById('btn-lobby').addEventListener('click', () => {
  running = false;
  scoreboardOpen = false;
  mouseFire = false;
  mouseAds = false;
  document.getElementById('scoreboard').classList.add('hidden');
  document.getElementById('rtt-badge').classList.add('hidden');
  if (document.pointerLockElement) document.exitPointerLock();
  closePeer();
  gameContainer.classList.add('hidden');
  lobbyEl.classList.remove('hidden');
});

// --- Serverless WebRTC P2P ---
function createPeerConnection() {
  closePeer();
  const conn = new RTCPeerConnection({
    iceServers: [{ urls: 'stun:stun.l.google.com:19302' }],
  });
  conn.addEventListener('connectionstatechange', () => {
    if (conn.connectionState === 'failed' || conn.connectionState === 'disconnected' || conn.connectionState === 'closed') {
      if (running && (currentMode === 'host' || currentMode === 'guest')) {
        peerDisconnected = true;
      }
    }
  });
  return conn;
}

function waitForIceComplete(conn) {
  return new Promise((resolve) => {
    if (conn.iceGatheringState === 'complete') return resolve();
    const timer = setTimeout(resolve, 2500);
    conn.addEventListener('icegatheringstatechange', () => {
      if (conn.iceGatheringState === 'complete') {
        clearTimeout(timer);
        resolve();
      }
    });
  });
}

function setupUnreliableChannel(channel, role) {
  dc = channel;
  dc.onmessage = (e) => {
    if (!engine) return;
    if (role === 'host') {
      engine.set_remote_input(e.data);
    } else {
      engine.apply_snapshot(e.data);
    }
  };
  dc.onopen = () => {
    startMatch(role, bestOf, 'medium');
  };
  dc.onclose = () => {
    if (running) peerDisconnected = true;
  };
}

function setupReliableChannel(channel) {
  dcReliable = channel;
  dcReliable.onmessage = (e) => {
    try {
      const msg = JSON.parse(e.data);
      if (msg.type === 'ping' && dcReliable.readyState === 'open') {
        dcReliable.send(JSON.stringify({ type: 'pong', t: msg.t }));
      } else if (msg.type === 'pong') {
        lastRttMs = Math.max(0, Math.round(performance.now() - msg.t));
        document.getElementById('rtt-badge').textContent = `${lastRttMs} ms`;
      } else if (msg.type === 'rematch') {
        doRematchLocal();
      }
    } catch {}
  };
}

function flashCopied(btn, origLabel) {
  btn.textContent = 'Copied!';
  setTimeout(() => { btn.textContent = origLabel; }, 1200);
}

document.getElementById('btn-host-create').addEventListener('click', async () => {
  const btn = document.getElementById('btn-host-create');
  btn.disabled = true;
  btn.textContent = 'Gathering ICE...';
  try {
    pc = createPeerConnection();
    const channel = pc.createDataChannel('gunduel', { ordered: false, maxRetransmits: 0 });
    const reliable = pc.createDataChannel('gunduel-ctrl', { ordered: true });
    setupUnreliableChannel(channel, 'host');
    setupReliableChannel(reliable);

    const offer = await pc.createOffer();
    await pc.setLocalDescription(offer);
    await waitForIceComplete(pc);

    const payload = btoa(JSON.stringify({ sdp: pc.localDescription, bo: bestOf, map: selectedMap }));
    document.getElementById('host-offer').value = payload;
    document.getElementById('host-p2p-panel').classList.remove('hidden');
  } catch (err) {
    alert('Failed to create offer: ' + err.message);
  } finally {
    btn.disabled = false;
    btn.textContent = 'Create Offer Code';
  }
});

document.getElementById('btn-copy-offer').addEventListener('click', () => {
  navigator.clipboard.writeText(document.getElementById('host-offer').value);
  flashCopied(document.getElementById('btn-copy-offer'), 'Copy Offer Code');
});

document.getElementById('btn-host-connect').addEventListener('click', async () => {
  try {
    const raw = document.getElementById('host-answer').value.trim();
    const parsed = JSON.parse(atob(raw));
    await pc.setRemoteDescription(parsed.sdp);
  } catch (err) {
    alert('Invalid Answer Code: ' + err.message);
  }
});

document.getElementById('btn-guest-join').addEventListener('click', async () => {
  const btn = document.getElementById('btn-guest-join');
  btn.disabled = true;
  btn.textContent = 'Gathering ICE...';
  try {
    const raw = document.getElementById('guest-offer').value.trim();
    const parsed = JSON.parse(atob(raw));
    bestOf = parsed.bo || 5;
    bestOfInput.value = bestOf;
    selectedMap = parsed.map || 'courtyard';
    document.querySelectorAll('.map-btn').forEach((b) => {
      b.classList.toggle('active', b.dataset.map === selectedMap);
    });

    pc = createPeerConnection();
    pc.ondatachannel = (ev) => {
      if (ev.channel.label === 'gunduel-ctrl') {
        setupReliableChannel(ev.channel);
      } else {
        setupUnreliableChannel(ev.channel, 'guest');
      }
    };

    await pc.setRemoteDescription(parsed.sdp);
    const answer = await pc.createAnswer();
    await pc.setLocalDescription(answer);
    await waitForIceComplete(pc);

    const ansPayload = btoa(JSON.stringify({ sdp: pc.localDescription }));
    document.getElementById('guest-answer').value = ansPayload;
    document.getElementById('guest-p2p-panel').classList.remove('hidden');
  } catch (err) {
    alert('Invalid Offer Code: ' + err.message);
  } finally {
    btn.disabled = false;
    btn.textContent = 'Generate Answer';
  }
});

document.getElementById('btn-copy-answer').addEventListener('click', () => {
  navigator.clipboard.writeText(document.getElementById('guest-answer').value);
  flashCopied(document.getElementById('btn-copy-answer'), 'Copy Answer Code');
});

// --- Pointer Lock & Controls ---
canvas.addEventListener('click', () => {
  ensureAudio();
  if (running && document.pointerLockElement !== canvas) {
    canvas.requestPointerLock();
  }
});

document.addEventListener('pointerlockchange', () => {
  const locked = document.pointerLockElement === canvas;
  document.getElementById('lock-prompt').classList.toggle('hidden', locked);
  if (!locked) {
    mouseFire = false;
    mouseAds = false;
  }
});

document.addEventListener('mousemove', (e) => {
  if (document.pointerLockElement !== canvas) return;
  const sens = mouseAds ? 0.0014 : 0.0022;
  yaw += e.movementX * sens;
  pitch = Math.max(-1.48, Math.min(1.48, pitch - e.movementY * sens));
});

window.addEventListener('mousedown', (e) => {
  if (document.pointerLockElement !== canvas) return;
  if (e.button === 0) mouseFire = true;
  if (e.button === 2) mouseAds = true;
});

window.addEventListener('mouseup', (e) => {
  if (e.button === 0) mouseFire = false;
  if (e.button === 2) mouseAds = false;
});

window.addEventListener('contextmenu', (e) => {
  if (running) e.preventDefault();
});

window.addEventListener('keydown', (e) => {
  if (running && e.code === 'Tab') {
    e.preventDefault();
    scoreboardOpen = true;
    return;
  }
  keys.add(e.code);
  if (e.code === 'Digit1') pendingSlot = 1;
  if (e.code === 'Digit2') pendingSlot = 2;
  if (e.code === 'KeyG' || e.code === 'Digit3') pendingThrow = true;
  if (e.code === 'KeyR') pendingReload = true;
});

window.addEventListener('keyup', (e) => {
  if (e.code === 'Tab') {
    scoreboardOpen = false;
    return;
  }
  keys.delete(e.code);
});

window.addEventListener('wheel', (e) => {
  if (document.pointerLockElement !== canvas) return;
  pendingSlot = e.deltaY > 0 ? 2 : 1;
});

// --- Voxel Radar & HUD ---
function drawRadar(hud) {
  const w = radarCanvas.width;
  const h = radarCanvas.height;
  const ctx = radarCtx;

  const scale = w / 84;
  const toX = (x) => w * 0.5 + x * scale;
  const toY = (z) => h * 0.5 + z * scale;

  // Map-specific radar terrain base
  if (selectedMap === 'urban') {
    ctx.fillStyle = '#3c4047';
    ctx.fillRect(0, 0, w, h);
    // Sidewalk apron
    ctx.fillStyle = '#737880';
    ctx.fillRect(toX(-23), toY(-21), 46 * scale, 42 * scale);
    // Building interior floor
    ctx.fillStyle = '#a4a8b0';
    ctx.fillRect(toX(-18), toY(-16), 36 * scale, 32 * scale);
    // Road center yellow stripe hint
    ctx.fillStyle = '#d4ba48';
    ctx.fillRect(toX(-0.6), toY(-37), 1.2 * scale, 15.5 * scale);
    ctx.fillRect(toX(-0.6), toY(21.5), 1.2 * scale, 15.5 * scale);
  } else if (selectedMap === 'jungle') {
    ctx.fillStyle = '#2d5c2b';
    ctx.fillRect(0, 0, w, h);
    // Dirt trails
    ctx.fillStyle = '#6c5034';
    ctx.fillRect(toX(-2.2), toY(-37), 4.4 * scale, 74 * scale);
    ctx.fillRect(toX(-28), toY(-2), 56 * scale, 4 * scale);
  } else {
    ctx.fillStyle = '#4e8c3a';
    ctx.fillRect(0, 0, w, h);
    // Stone paths
    ctx.fillStyle = '#8b8e93';
    ctx.fillRect(toX(-3), toY(-37), 6 * scale, 74 * scale);
    ctx.fillRect(toX(-28), toY(-2.5), 56 * scale, 5 * scale);
  }

  // Actual arena cover blocks!
  for (const r of radarBlocks) {
    if (r.kind === 1) ctx.fillStyle = '#b63932';
    else if (r.kind === 2) ctx.fillStyle = '#3862ad';
    else if (r.kind === 3) ctx.fillStyle = '#9e7342';
    else if (r.kind === 4) ctx.fillStyle = selectedMap === 'jungle' ? '#567850' : '#f3c62f';
    else if (r.kind === 5) ctx.fillStyle = 'rgba(78, 168, 56, 0.72)';
    else if (r.kind === 6) ctx.fillStyle = '#472f1c';
    else ctx.fillStyle = selectedMap === 'urban' ? '#24272c' : '#62666d';
    ctx.fillRect(toX(r.x), toY(r.z), Math.max(2, r.w * scale), Math.max(2, r.h * scale));
  }

  // Outer perimeter stone border
  ctx.strokeStyle = '#34373b';
  ctx.lineWidth = 3;
  ctx.strokeRect(toX(-40), toY(-40), 80 * scale, 80 * scale);

  // Next zone circle (white dashed)
  if (hud.z_next_r > 0.5) {
    ctx.beginPath();
    ctx.setLineDash([4, 3]);
    ctx.strokeStyle = 'rgba(255, 255, 255, 0.85)';
    ctx.lineWidth = 1.5;
    ctx.arc(toX(hud.z_tx), toY(hud.z_tz), hud.z_next_r * scale, 0, Math.PI * 2);
    ctx.stroke();
    ctx.setLineDash([]);
  }

  // Current Blue World Border
  ctx.beginPath();
  ctx.strokeStyle = '#3ad4ff';
  ctx.lineWidth = 2.5;
  ctx.arc(toX(hud.zx), toY(hud.zz), Math.max(1, hud.zr * scale), 0, Math.PI * 2);
  ctx.stroke();

  // Player arrow
  const px = toX(hud.px);
  const py = toY(hud.pz);
  ctx.save();
  ctx.translate(px, py);
  ctx.rotate(hud.pyaw);
  ctx.fillStyle = '#ffe066';
  ctx.strokeStyle = '#111';
  ctx.lineWidth = 1.2;
  ctx.beginPath();
  ctx.moveTo(0, -6.5);
  ctx.lineTo(5, 5);
  ctx.lineTo(-5, 5);
  ctx.closePath();
  ctx.fill();
  ctx.stroke();
  ctx.restore();
}

function updateHud(hud) {
  document.getElementById('hp-val').textContent = Math.ceil(hud.hp);
  const hpFill = document.getElementById('hp-bar-fill');
  hpFill.style.width = `${Math.max(0, hud.hp)}%`;
  hpFill.style.background = hud.hp > 50 ? '#e03c31' : hud.hp > 25 ? '#e68c1a' : '#ff1e1e';

  document.getElementById('score-you').textContent = hud.scores[0];
  document.getElementById('score-opp').textContent = hud.scores[1];
  document.getElementById('round-meta').textContent =
    currentMode === 'practice' ? 'SOLO RANGE' : `ROUND ${hud.round_idx} • BO${hud.best_of}`;

  const zMins = Math.floor(hud.zone_time_to_next / 60);
  const zSecs = Math.floor(hud.zone_time_to_next % 60).toString().padStart(2, '0');
  document.getElementById('zone-pill').textContent =
    `BORDER PHASE ${hud.zone_phase} • ${zMins}:${zSecs}${hud.zone_dps > 0 ? ` (${hud.zone_dps} DPS)` : ''}`;
  document.getElementById('kit-pill').textContent = `KIT: ${(hud.loadout_name || 'RIFLEMAN').toUpperCase()}`;

  document.getElementById('zone-warn').classList.toggle('hidden', !hud.outside_zone);
  document.getElementById('zone-vignette').classList.toggle('active', hud.outside_zone);
  document.getElementById('stealth-badge').classList.toggle('hidden', !hud.concealed);
  document.getElementById('bush-vignette').classList.toggle('active', !!hud.concealed);

  document.getElementById('weapon-name').textContent = hud.reloading
    ? `${hud.weapon_name} [RELOADING]`
    : hud.weapon_name;
  document.getElementById('ammo-mag').textContent = hud.ammo;
  document.getElementById('ammo-res').textContent = hud.reserve;

  // Minecraft hotbar slots
  document.getElementById('slot-1-name').textContent = shortWeapon(hud.primary_name);
  document.getElementById('slot-2-name').textContent = shortWeapon(hud.secondary_name);
  document.getElementById('slot-util-name').textContent = shortWeapon(hud.util_name);
  document.getElementById('slot-util-count').textContent = hud.util_count;
  document.getElementById('slot-1').classList.toggle('active', hud.slot === 0);
  document.getElementById('slot-2').classList.toggle('active', hud.slot === 1);

  // Flash & Damage indicator
  document.getElementById('flash-overlay').style.opacity = hud.flash_blind.toFixed(2);
  const dmgEl = document.getElementById('dmg-indicator');
  dmgEl.style.opacity = hud.damage_dir_timer > 0 ? Math.min(1, hud.damage_dir_timer).toFixed(2) : '0';
  dmgEl.style.transform = `rotate(${hud.damage_dir_angle}rad)`;

  // Crosshair spread & hitmarker
  const ch = document.getElementById('crosshair');
  ch.style.opacity = hud.ads ? '0.38' : '1';
  const sp = hud.spread_px;
  ch.querySelector('.ch-top').style.bottom = `${sp}px`;
  ch.querySelector('.ch-bot').style.top = `${sp}px`;
  ch.querySelector('.ch-left').style.right = `${sp}px`;
  ch.querySelector('.ch-right').style.left = `${sp}px`;

  const hm = document.getElementById('hitmarker');
  hm.classList.toggle('hidden', !hud.hit_marker);
  hm.classList.toggle('headshot', hud.hit_marker_head);

  // Reset facing direction cleanly at the start of every new round
  if (hud.round_idx !== lastRoundIdx) {
    lastRoundIdx = hud.round_idx;
    yaw = currentMode === 'guest' ? 0.0 : Math.PI;
    pitch = 0.0;
  }

  // Killfeed (safe DOM text)
  const kfEl = document.getElementById('killfeed');
  kfEl.replaceChildren(
    ...hud.killfeed.map((k) => {
      const div = document.createElement('div');
      div.className = 'kf-item';
      div.textContent = k;
      return div;
    })
  );

  // Tab Scoreboard & Loadout Info
  const sbEl = document.getElementById('scoreboard');
  sbEl.classList.toggle('hidden', !scoreboardOpen);
  if (scoreboardOpen) {
    const modeLabel = currentMode === 'practice'
      ? 'SOLO RANGE'
      : currentMode === 'host'
        ? 'P2P HOST'
        : currentMode === 'guest'
          ? 'P2P GUEST'
          : 'PLAYER VS AI';
    document.getElementById('sb-mode').textContent = modeLabel;
    document.getElementById('sb-map').textContent = (hud.map_name || selectedMap).toUpperCase();
    document.getElementById('sb-format').textContent = `BEST OF ${hud.best_of}`;
    document.getElementById('sb-you').textContent = hud.scores[0];
    document.getElementById('sb-opp').textContent = hud.scores[1];
    document.getElementById('sb-round').textContent = hud.round_idx;
    document.getElementById('sb-kit-name').textContent = (hud.loadout_name || 'RIFLEMAN').toUpperCase();
    document.getElementById('sb-primary').textContent = hud.primary_name;
    document.getElementById('sb-secondary').textContent = hud.secondary_name;
    document.getElementById('sb-util').textContent = hud.util_name;
  }

  // Phase banners & countdown ticks
  const banner = document.getElementById('center-banner');
  const endModal = document.getElementById('match-end-modal');
  if (peerDisconnected) {
    banner.textContent = 'OPPONENT DISCONNECTED';
    banner.classList.remove('hidden');
  } else if (hud.phase === 'Freeze') {
    const tick = Math.ceil(hud.phase_timer);
    if (tick !== lastFreezeTick && tick > 0) {
      lastFreezeTick = tick;
      playTone(440, 0.08, 0.12, 'square');
    }
    banner.textContent = `FIGHT IN ${tick}`;
    banner.classList.remove('hidden');
    endModal.classList.add('hidden');
  } else if (hud.phase === 'RoundEnd') {
    lastFreezeTick = -1;
    banner.textContent =
      hud.last_round_winner === 0 ? 'ROUND WON' : hud.last_round_winner === 1 ? 'ROUND LOST' : 'DRAW';
    banner.classList.remove('hidden');
  } else if (hud.phase === 'MatchEnd') {
    lastFreezeTick = -1;
    banner.classList.add('hidden');
    endModal.classList.remove('hidden');
    const won = hud.scores[0] > hud.scores[1];
    document.getElementById('match-end-title').textContent = won ? 'VICTORY!' : 'DEFEAT';
    document.getElementById('match-end-sub').textContent = `Final Score ${hud.scores[0]} - ${hud.scores[1]}`;
    if (document.pointerLockElement) document.exitPointerLock();
  } else {
    lastFreezeTick = -1;
    banner.classList.add('hidden');
    endModal.classList.add('hidden');
  }

  drawRadar(hud);
  handleAudioEvents(hud.audio);
}

// --- Main Loop ---
let lastTime = performance.now();
function loop(now) {
  if (!running || !engine) return;
  const dt = (now - lastTime) / 1000;
  lastTime = now;

  fpsFrames++;
  fpsTimer += dt;
  if (fpsTimer >= 0.5) {
    lastFps = Math.round(fpsFrames / fpsTimer);
    document.getElementById('fps-badge').textContent = `${lastFps} FPS`;
    fpsFrames = 0;
    fpsTimer = 0;
  }

  const moveFwd = (keys.has('KeyW') ? 1 : 0) - (keys.has('KeyS') ? 1 : 0);
  const moveRight = (keys.has('KeyD') ? 1 : 0) - (keys.has('KeyA') ? 1 : 0);
  const input = {
    move_fwd: moveFwd,
    move_right: moveRight,
    yaw,
    pitch,
    jump: keys.has('Space'),
    crouch: keys.has('KeyC') || keys.has('ControlLeft'),
    sprint: keys.has('ShiftLeft') || keys.has('ShiftRight'),
    fire: mouseFire,
    ads: mouseAds,
    reload: pendingReload,
    switch_slot: pendingSlot,
    throw_util: pendingThrow,
  };
  pendingSlot = 0;
  pendingThrow = false;
  pendingReload = false;

  const inputJson = JSON.stringify(input);
  const hudJson = engine.tick_and_render(dt, canvas.width, canvas.height, inputJson);
  const hud = JSON.parse(hudJson);
  updateHud(hud);

  // P2P DataChannel sync (up to 60Hz)
  if (dc && dc.readyState === 'open' && now - lastNetSend >= 16) {
    lastNetSend = now;
    if (currentMode === 'host') {
      dc.send(engine.export_snapshot());
    } else if (currentMode === 'guest') {
      dc.send(inputJson);
    }
  }

  // Lightweight RTT ping over reliable channel (every 1s)
  if (dcReliable && dcReliable.readyState === 'open' && now - lastPingSend >= 1000) {
    lastPingSend = now;
    dcReliable.send(JSON.stringify({ type: 'ping', t: now }));
  }

  requestAnimationFrame(loop);
}
