import { start as startCheck } from './phone-check-v1.js';

export function start(options) {
  startCheck({ ...options, watchStartup });
}

// The standalone page owns its deadlines and records its outcome even if this
// optional module takes longer to arrive than the app's first frame.
function watchStartup({ stageSet, secs, last, marks, firstFrame, summarize }) {
  function reportStage({ name, value, at, item, summary }) {
    switch (name) {
      case 'compiled':
        stageSet('compiled', 'ok', `module compiled at ${secs(at)}`);
        break;
      case 'presented':
        firstFrame(at);
        break;
      case 'error':
        stageSet(item, 'fail', `error at ${secs(at)}: ${value} · ${last()}`);
        break;
      case 'deadline':
        stageSet('firstframe', 'fail', `no first frame 30 s after boot · ${last()}${value?.trim() ? ` · page says: ${value.trim()}` : ''} · ${marks() || 'no marks'}`);
        break;
    }
    if (summary) summarize();
  }
  for (const stage of window.highstateStartupStages ?? []) reportStage(stage);
  document.addEventListener('highstatestartupstage', event => reportStage(event.detail));
}
