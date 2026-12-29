import type { Page } from "@playwright/test";
import type {
  ApiRequest,
  HistoryEntry,
  ResponseData,
  Variable,
} from "../src/lib/types";

export interface TauriMockSeed {
  requests?: ApiRequest[];
  scratch?: ApiRequest | null;
  variables?: Variable[];
  history?: HistoryEntry[];
  sendResponse?: ResponseData;
  sendError?: string | null;
  hangSend?: boolean;
  parseCurlResult?: ApiRequest | null;
  parseCurlError?: string | null;
}

export interface RecordedCall {
  cmd: string;
  args: Record<string, unknown>;
}

const DEFAULT_RESPONSE: ResponseData = {
  status: 200,
  headers: [{ key: "content-type", value: "application/json", enabled: true }],
  durationMs: 42,
  sizeBytes: 31,
  bodyText: '{"ok":true,"message":"hello"}',
  bodyBase64: null,
  contentType: "application/json",
  tooLarge: false,
};

/**
 * Installs an in-memory mock for `window.__TAURI_INTERNALS__.invoke` before
 * the app loads, so Playwright can test the real Svelte UI in a browser
 * without running the Tauri/Rust backend.
 */
export async function installTauriMock(
  page: Page,
  seed: TauriMockSeed = {},
): Promise<void> {
  const payload = {
    requests: seed.requests ?? [],
    scratch: seed.scratch ?? null,
    variables: seed.variables ?? [],
    history: seed.history ?? [],
    sendResponse: seed.sendResponse ?? DEFAULT_RESPONSE,
    sendError: seed.sendError ?? null,
    hangSend: seed.hangSend ?? false,
    parseCurlResult: seed.parseCurlResult ?? null,
    parseCurlError: seed.parseCurlError ?? null,
  };

  await page.addInitScript((init) => {
    // Use JSON cloning (not structuredClone) to match real Tauri IPC and stay
    // safe on Svelte 5 $state proxies passed by components.
    const clone = <T,>(value: T): T => JSON.parse(JSON.stringify(value)) as T;

    const requests = new Map<string, ApiRequest>(
      init.requests.map((r) => [r.id, clone(r)]),
    );
    let scratch: ApiRequest | null = init.scratch ? clone(init.scratch) : null;
    let variables: Variable[] = clone(init.variables);
    let history: HistoryEntry[] = clone(init.history);
    const calls: RecordedCall[] = [];
    let pendingSendReject: ((error: Error) => void) | null = null;

    const toSummary = (r: ApiRequest) => ({
      id: r.id,
      name: r.name,
      method: r.method,
      url: r.url,
    });

    async function invoke(cmd: string, args: Record<string, unknown> = {}) {
      calls.push({ cmd, args: clone(args) });

      switch (cmd) {
        case "list_requests":
          return Array.from(requests.values()).map(toSummary);
        case "load_request": {
          const found = requests.get(String(args.id));
          if (!found) throw new Error(`Request not found: ${String(args.id)}`);
          return clone(found);
        }
        case "save_request": {
          const req = args.request as ApiRequest;
          requests.set(req.id, clone(req));
          return;
        }
        case "delete_request":
          requests.delete(String(args.id));
          return;
        case "load_scratch":
          return scratch ? clone(scratch) : null;
        case "save_scratch":
          scratch = clone(args.request as ApiRequest);
          return;
        case "clear_scratch":
          scratch = null;
          return;
        case "load_variables":
          return clone(variables);
        case "save_variables":
          variables = clone(args.variables as Variable[]);
          return;
        case "load_history":
          return clone(history);
        case "append_history":
          history = [clone(args.entry as HistoryEntry), ...history];
          return;
        case "clear_history":
          history = [];
          return;
        case "parse_curl": {
          if (init.parseCurlError) throw new Error(init.parseCurlError);
          if (init.parseCurlResult) return clone(init.parseCurlResult);
          return {
            version: 1,
            id: "parsed-curl",
            name: "",
            method: "POST",
            url: "https://api.example.com/items",
            params: [],
            headers: [],
            body: { kind: "none", content: "", fields: [], multipartFields: [] },
            auth: { kind: "none", token: "", username: "", password: "" },
          };
        }
        case "generate_curl": {
          const req = args.request as ApiRequest;
          return `curl -X ${req.method} '${req.url}'`;
        }
        case "send_request": {
          if (init.hangSend) {
            return new Promise((_resolve, reject) => {
              pendingSendReject = reject;
            });
          }
          if (init.sendError) throw new Error(init.sendError);
          return clone(init.sendResponse);
        }
        case "cancel_send": {
          pendingSendReject?.(new Error("request cancelled"));
          pendingSendReject = null;
          return;
        }
        default:
          throw new Error(`Unmocked Tauri command: ${cmd}`);
      }
    }

    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {
      invoke,
    };
    (window as unknown as Record<string, unknown>).__TAURI_MOCK_CALLS__ = calls;
  }, payload);
}

export function getMockCalls(page: Page): Promise<RecordedCall[]> {
  return page.evaluate(
    () =>
      ((window as unknown as Record<string, unknown>)
        .__TAURI_MOCK_CALLS__ as RecordedCall[]) ?? [],
  );
}
