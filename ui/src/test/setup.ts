import { clearMocks } from "@tauri-apps/api/mocks";
import { cleanup } from "@testing-library/react";
import { afterEach } from "vitest";
import { useMap } from "../cleanup/mapStore";
import { useManager } from "../manager/state";
import { useApp } from "../shared/store";

// jsdom has no dialogs or layout; these are the parts the interface uses.
HTMLDialogElement.prototype.showModal = function () {
  this.open = true;
};
HTMLDialogElement.prototype.close = function () {
  this.open = false;
};
Element.prototype.scrollIntoView = () => undefined;
// The virtualizer draws nothing in a box without a size.
Object.defineProperties(HTMLElement.prototype, {
  offsetHeight: { configurable: true, get: () => 600 },
  offsetWidth: { configurable: true, get: () => 800 },
});
Object.defineProperties(Element.prototype, {
  clientHeight: { configurable: true, get: () => 600 },
  clientWidth: { configurable: true, get: () => 800 },
});
Element.prototype.scrollTo = () => undefined;

const app = useApp.getState();
const manager = useManager.getState();
const map = useMap.getState();
afterEach(async () => {
  cleanup();
  // Event subscriptions end asynchronously and still need the mock.
  await new Promise((r) => setTimeout(r, 0));
  clearMocks();
  localStorage.clear();
  useApp.setState(app, true);
  useManager.setState(manager, true);
  useMap.setState(map, true);
});
