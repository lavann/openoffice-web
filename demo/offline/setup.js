'use strict';

const scope = new URL('./', location.href).href;
const button = document.getElementById('enable');
const statusLine = document.getElementById('status');
const launch = document.getElementById('launch');
const clear = document.getElementById('clear');
const install = document.getElementById('install');
const instructions = document.getElementById('instructions');
const verify = document.getElementById('verify');
let promptEvent;

window.addEventListener('beforeinstallprompt', event => {
  event.preventDefault();
  promptEvent = event;
  install.hidden = launch.hidden;
});
install.onclick = async () => {
  if (!promptEvent) return;
  const event = promptEvent;
  promptEvent = null;
  install.hidden = true;
  await event.prompt();
};
window.addEventListener('appinstalled', () => {
  promptEvent = null;
  install.hidden = true;
});

async function registration() {
  const active = await navigator.serviceWorker.getRegistration(scope);
  return active?.scope === scope ? active : null;
}

function state(worker, repair = false) {
  return new Promise((resolve, reject) => {
    const channel = new MessageChannel();
    const timeout = setTimeout(() => {
      channel.port1.close();
      reject(new Error('No offline response'));
    }, repair ? 60000 : 10000);
    channel.port1.onmessage = event => {
      clearTimeout(timeout);
      channel.port1.close();
      resolve(event.data);
    };
    worker.postMessage(repair ? 'calc-offline-repair' : 'calc-offline-state', [channel.port2]);
  });
}

function render(ready, message) {
  launch.hidden = instructions.hidden = verify.hidden = !ready;
  install.hidden = !ready || !promptEvent;
  button.hidden = ready;
  statusLine.textContent = message;
}

function offerDownload(message) {
  render(false, message);
  button.hidden = true;
  document.querySelector('.actions').append(document.getElementById('fallback'));
  document.getElementById('alternative').hidden = true;
}

async function inspect(message) {
  const reg = await registration();
  clear.hidden = !reg && !(await caches.keys()).some(key => key.startsWith('hart-office-calc-offline-v1-'));
  if (reg?.active) {
    const result = await state(reg.active);
    if (result.ready) {
      render(true, 'Ready offline on this device.');
      return;
    }
  }
  render(false, message || (reg ? 'Some app files are missing or damaged. Reconnect and enable offline access again.' :
    'Offline access is off on this device.'));
}

function activated(worker) {
  return new Promise((resolve, reject) => {
    function check() {
      if (!['activated','redundant'].includes(worker.state)) return;
      worker.removeEventListener('statechange', check);
      if (worker.state === 'activated') resolve();
      else reject(new Error('Installation failed'));
    }
    worker.addEventListener('statechange', check);
    check();
  });
}

async function run(action) {
  button.disabled = clear.disabled = verify.disabled = true;
  try {
    await action();
  } catch (error) {
    if (['NotAllowedError','SecurityError'].includes(error.name)) {
      offerDownload('This browser blocked offline storage. Download standalone Calc instead.');
      return;
    }
    render(false, 'Offline access could not be verified. Check the connection and available storage, then try again.');
  } finally {
    button.disabled = clear.disabled = verify.disabled = false;
  }
}

verify.onclick = () => run(async () => {
  statusLine.textContent = 'Checking offline files…';
  launch.hidden = true;
  await inspect();
  if (!launch.hidden) statusLine.textContent = 'Ready offline. All app files checked on this device.';
  else button.focus();
});

button.onclick = () => run(async () => {
  statusLine.textContent = 'Preparing Calc for offline use…';
  let reg;
  try {
    reg = await navigator.serviceWorker.register('./worker.js', { scope, updateViaCache:'none' });
  } catch (error) {
    if (!['NotAllowedError','SecurityError'].includes(error.name)) throw error;
  }
  if (!reg) {
    offerDownload('This browser blocked offline registration. Download standalone Calc instead.');
    return;
  }
  const worker = reg.installing || reg.waiting || reg.active;
  if (!worker) throw new Error('No worker');
  await activated(worker);
  if (!(await state(worker)).ready && !(await state(worker, true)).ready) {
    render(false, 'Could not restore the offline files. Check your connection and try again.');
    return;
  }
  await inspect();
});

clear.onclick = () => run(async () => {
  const reg = await registration();
  if (reg) await reg.unregister();
  for (const key of await caches.keys()) {
    if (key.startsWith('hart-office-calc-offline-v1-')) await caches.delete(key);
  }
  clear.hidden = true;
  render(false, 'Offline app files removed. Your workbooks and recovery copies are unchanged.');
});

if (isSecureContext && 'serviceWorker' in navigator && 'caches' in window) {
  run(() => inspect());
} else {
  offerDownload('This browser cannot store the offline app. Download standalone Calc or use the regular editor.');
}
