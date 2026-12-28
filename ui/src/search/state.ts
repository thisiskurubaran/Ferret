import { create } from "zustand";
import type { Filters } from "../bindings/Filters";
import type { SavedSearch } from "../bindings/SavedSearch";
import type { SearchMode } from "../bindings/SearchMode";
import type { SearchRequest } from "../bindings/SearchRequest";

export const NO_FILTERS: Filters = {
  kinds: [],
  exts: [],
  min_size: null,
  max_size: null,
  after: null,
  before: null,
  tags: [],
  within: null,
};

interface SearchStore {
  text: string;
  mode: SearchMode;
  /** Age such as "7d", or empty. Sent as `modified:<7d`, so a saved search stays relative to today. */
  age: string;
  filters: Filters;
  /** Grows when saved searches change, so the sidebar reloads them. */
  savedVersion: number;
  openSaved: (s: SavedSearch) => void;
  use: (r: SearchRequest) => void;
}

/** Kept outside the page, so a search is still there after opening a result. */
export const useSearch = create<SearchStore>((set) => ({
  text: "",
  mode: "all",
  age: "",
  filters: NO_FILTERS,
  savedVersion: 0,
  openSaved: (s) =>
    set({
      age: "",
      text: s.request.text,
      mode: s.request.mode,
      filters: s.request.filters,
    }),
  use: (r) => set({ age: "", text: r.text, mode: r.mode, filters: r.filters }),
}));
