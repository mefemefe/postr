import { invoke } from "@tauri-apps/api/core";
import type {
  ApiRequest,
  HistoryEntry,
  RequestSummary,
  ResponseData,
  Variable,
} from "./types";

// One thin wrapper per Tauri command. Components call these, never invoke() directly.
export const api = {
  listRequests: () => invoke<RequestSummary[]>("list_requests"),
  loadRequest: (id: string) => invoke<ApiRequest>("load_request", { id }),
  saveRequest: (request: ApiRequest) => invoke<void>("save_request", { request }),
  deleteRequest: (id: string) => invoke<void>("delete_request", { id }),
  loadScratch: () => invoke<ApiRequest | null>("load_scratch"),
  saveScratch: (request: ApiRequest) => invoke<void>("save_scratch", { request }),
  clearScratch: () => invoke<void>("clear_scratch"),
  loadVariables: () => invoke<Variable[]>("load_variables"),
  saveVariables: (variables: Variable[]) =>
    invoke<void>("save_variables", { variables }),
  loadHistory: () => invoke<HistoryEntry[]>("load_history"),
  appendHistory: (entry: HistoryEntry) => invoke<void>("append_history", { entry }),
  clearHistory: () => invoke<void>("clear_history"),
  parseCurl: (command: string) => invoke<ApiRequest>("parse_curl", { command }),
  generateCurl: (request: ApiRequest) => invoke<string>("generate_curl", { request }),
  // The backend times out at 30s, but if the IPC round-trip itself ever
  // wedges, the UI must not sit in the sending state forever — race it with
  // a slightly longer deadline and fail visibly instead.
  sendRequest: async (request: ApiRequest, sendId: string): Promise<ResponseData> => {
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
        invoke<ResponseData>("send_request", { sendId, request }),
        deadline,
      ]);
    } finally {
      clearTimeout(timer);
    }
  },
  cancelSend: (sendId: string) => invoke<void>("cancel_send", { sendId }),
};
