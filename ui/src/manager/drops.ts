import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useEffect } from "react";
import { api } from "../shared/ipc";
import { attempt, useApp } from "../shared/store";
import { dropOn } from "./state";

const target = (x: number, y: number) =>
  document.elementFromPoint(x / devicePixelRatio, y / devicePixelRatio)?.closest<HTMLElement>("[data-drop]");

/** Accepts files dragged from Ferret or any other app onto folders and the shelf. */
export function useDrops() {
  useEffect(() => {
    let lit: HTMLElement | null | undefined;
    const light = (el?: HTMLElement | null) => {
      if (el === lit) return;
      lit?.classList.remove("drop");
      el?.classList.add("drop");
      lit = el;
    };
    const pending = getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type === "leave") return light();
      const el = target(payload.position.x, payload.position.y);
      if (payload.type !== "drop") return light(el);
      light();
      const dest = el?.dataset["drop"];
      if (!dest || !payload.paths.length) return;
      if (dest === "shelf:")
        void attempt(api.shelfAdd(payload.paths)).then(() => useApp.getState().toast({ text: "Added to the shelf" }));
      else void dropOn(payload.paths, dest);
    });
    return () => void pending.then((stop) => stop());
  }, []);
}
