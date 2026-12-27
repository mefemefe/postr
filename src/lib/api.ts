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
  // The backend times out at 30s, but if the IPC round-trip itself ever
  // wedges, the UI must not sit on "Sending…" forever — race it with a
  // slightly longer deadline and fail visibly instead.
  sendRequest: async (request: ApiRequest): Promise<ResponseData> => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const deadline = new Promise<never>((_, reject) => {
      timer = setTimeout(
        () =>
          reject(
            new Error(
              "No response after 35 seconds — the request appears to have hung. " +
                "Check the terminal running the app for `send:` log lines.",
            ),
          ),
        35_000,
      );
    });
    try {
      return await Promise.race([
        invoke<ResponseData>("send_request", { request }),
        deadline,
      ]);
    } finally {
      clearTimeout(timer);
    }
  },
};
