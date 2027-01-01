// Reports download progress on the loading screen, and failures on the problem
// screen. Trunk calls these while it fetches the WebAssembly file.
export default function () {
  const bar = document.getElementById("boot-bar");
  const note = document.getElementById("boot-note");
  let shown = -1;
  return {
    onProgress({ current, total }) {
      window.firstbeepLoads(true);
      if (!total || !bar) return;
      const part = Math.min(current / total, 1);
      bar.style.transform = `scaleX(${part})`;
      const percent = Math.round(part * 100);
      if (percent !== shown && note) note.textContent = percent < 100 ? `Loading FirstBeep, ${percent} %` : "Starting";
      shown = percent;
    },
    onComplete() {
      window.firstbeepLoads(false);
    },
    onFailure(reason) {
      // A crash while starting has already been reported in more detail.
      window.firstbeepProblem("load", reason);
    },
  };
}
