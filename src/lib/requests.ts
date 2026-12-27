import type { ApiRequest, KvEntry, MultipartField } from "./types";

export const METHODS = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"] as const;

export function newKv(): KvEntry {
  return { key: "", value: "", enabled: true };
}

export function newMultipartField(isFile: boolean): MultipartField {
  return { key: "", value: "", enabled: true, isFile, fileName: "", contentBase64: "" };
}

export function newBlankRequest(): ApiRequest {
  return {
    version: 1,
    id: crypto.randomUUID(),
    name: "",
    method: "GET",
    url: "",
    params: [],
    headers: [],
    body: { kind: "none", content: "", fields: [], multipartFields: [] },
    auth: { kind: "none", token: "", username: "", password: "" },
  };
}

/** Colour tone class for an HTTP status code (shared by response pane + history). */
export function statusTone(status: number): string {
  if (status >= 500) return "s5xx";
  if (status >= 400) return "s4xx";
  if (status >= 300) return "s3xx";
  return "s2xx";
}

/** JSON deep clone — safe on Svelte $state proxies, unlike structuredClone. */
export function cloneRequest<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

/** Prefill for the Save-as prompt: "POST /users" style, falling back to the typed name. */
export function suggestRequestName(request: ApiRequest): string {
  try {
    const url = new URL(request.url);
    return `${request.method} ${url.pathname}`;
  } catch {
    return request.name.trim() || `${request.method} request`;
  }
}

/** True when a scratch request holds anything the user would mind losing. */
export function hasRequestContent(request: ApiRequest): boolean {
  return Boolean(
    request.url.trim() ||
      request.body.content ||
      request.params.some((p) => p.key || p.value) ||
      request.headers.some((h) => h.key || h.value) ||
      request.body.fields.some((f) => f.key || f.value) ||
      request.body.multipartFields.some((f) => f.key || f.value || f.fileName),
  );
}
