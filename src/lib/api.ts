import { invoke } from "@tauri-apps/api/core";
import type { ApiRequest, RequestSummary, ResponseData } from "./types";

// One thin wrapper per Tauri command. Components call these, never invoke() directly.
export const api = {
  listRequests: () => invoke<RequestSummary[]>("list_requests"),
  loadRequest: (id: string) => invoke<ApiRequest>("load_request", { id }),
  saveRequest: (request: ApiRequest) => invoke<void>("save_request", { request }),
  deleteRequest: (id: string) => invoke<void>("delete_request", { id }),
  loadScratch: () => invoke<ApiRequest | null>("load_scratch"),
  saveScratch: (request: ApiRequest) => invoke<void>("save_scratch", { request }),
  clearScratch: () => invoke<void>("clear_scratch"),
  sendRequest: (request: ApiRequest) => invoke<ResponseData>("send_request", { request }),
};
