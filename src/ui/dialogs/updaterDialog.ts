// Self-update dialog: status, progress bar, version line and Skip / Update.

import { button, el } from "../../lib/dom";
import * as api from "../../api";
import { errorMessage } from "../../api";
import { formatProgress } from "../../lib/format";
import { emit, state, subscribe } from "../../state";
import type { UpdaterState } from "../../types";
import { openModal } from "./modal";

function isActiveUpdater(updater: UpdaterState): boolean {
  if (updater.can_update || updater.restart_required) {
    return true;
  }
  const phase = (updater.phase || "").toLowerCase();
  return (
    updater.progress !== null ||
    ["downloading", "extracting", "installing", "applying", "restarting", "checking"].includes(
      phase,
    )
  );
}

export function maybeOpenUpdaterDialog(): void {
  if (!isActiveUpdater(state.updater)) {
    return;
  }
  let updating = false;
  let unsubscribe: (() => void) | null = null;

  const statusNode = el("div", { class: "modal-message", text: state.updater.status || "" });
  const versionNode = el("div", { class: "field-hint" });
  const progressFill = el("div", { class: "progress-fill", style: { width: "0%" } });
  const progressTrack = el("div", { class: "progress-track" }, progressFill);
  const errorNode = el("div", { class: "modal-error hidden" });

  const render = () => {
    const updater = state.updater;
    statusNode.textContent = updater.status || updater.phase || "";
    const current = updater.current_label || `v${state.appVersion}`;
    const latest = updater.latest_label ? ` -> ${updater.latest_label}` : "";
    versionNode.textContent = `Current: ${current}${latest}`;
    const percent = updater.progress !== null ? formatProgress(updater.progress) : "";
    if (updater.progress !== null) {
      progressTrack.classList.remove("hidden");
      progressFill.style.setProperty("width", percent || "0%");
    } else {
      progressTrack.classList.add("hidden");
    }
    if (updater.error) {
      errorNode.textContent = updater.error;
      errorNode.classList.remove("hidden");
    } else {
      errorNode.classList.add("hidden");
    }
    const phase = (updater.phase || "").toLowerCase();
    const finished = ["done", "complete", "completed", "installed", "failed", "error"].includes(phase);
    const footer: HTMLElement[] = [];
    if (updater.restart_required) {
      footer.push(
        button(
          "Close",
          () => {
            handle.close();
          },
          { variant: "ghost", iconName: "x" },
        ),
        button(
          "Restart",
          () => {
            void restart();
          },
          { variant: "primary", iconName: "rotate-cw" },
        ),
      );
    } else if (updater.can_update && !updating && !finished) {
      footer.push(
        button(
          "Skip",
          () => {
            void skip();
          },
          { variant: "ghost" },
        ),
        button(
          "Update",
          () => {
            void start();
          },
          { variant: "primary", iconName: "download" },
        ),
      );
    } else {
      footer.push(
        button(
          "Close",
          () => {
            handle.close();
          },
          { variant: "ghost", iconName: "x" },
        ),
      );
    }
    handle.setFooter(footer);
  };

  const skip = async () => {
    try {
      await api.skipUpdate();
    } catch (error) {
      errorNode.textContent = errorMessage(error);
      errorNode.classList.remove("hidden");
      return;
    }
    handle.close();
  };

  const start = async () => {
    updating = true;
    render();
    try {
      const next = await api.startUpdate();
      state.updater = next;
      updating = false;
      emit("updater");
      render();
    } catch (error) {
      updating = false;
      errorNode.textContent = errorMessage(error);
      errorNode.classList.remove("hidden");
      render();
    }
  };

  const restart = async () => {
    try {
      await api.restartApp();
    } catch (error) {
      errorNode.textContent = errorMessage(error);
      errorNode.classList.remove("hidden");
    }
  };

  const handle = openModal({
    title: "Update Available",
    size: "md",
    body: [statusNode, versionNode, progressTrack, errorNode],
    footer: null,
    onClose: () => {
      if (unsubscribe) {
        unsubscribe();
        unsubscribe = null;
      }
    },
  });
  unsubscribe = subscribe("updater", render);
  render();
}
