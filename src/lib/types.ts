// These mirror the Rust models in src-tauri/src/models.rs (camelCase serde).

export interface KvEntry {
  key: string;
  value: string;
  enabled: boolean;
}

export type BodyKind = "none" | "json" | "raw" | "form" | "multipart";

export interface MultipartField {
  key: string;
  value: string;
  enabled: boolean;
  isFile: boolean;
  fileName: string;
  contentBase64: string;
}

export interface RequestBody {
  kind: BodyKind;
  content: string;
  fields: KvEntry[];
  multipartFields: MultipartField[];
}

export type AuthKind = "none" | "bearer" | "basic";

export interface RequestAuth {
  kind: AuthKind;
  token: string;
  username: string;
  password: string;
}

export interface ApiRequest {
  version: number;
  id: string;
  name: string;
  method: string;
  url: string;
  params: KvEntry[];
  headers: KvEntry[];
  body: RequestBody;
  auth: RequestAuth;
}

export interface RequestSummary {
  id: string;
  name: string;
  method: string;
  url: string;
}

export interface Variable {
  key: string;
  value: string;
  secret: boolean;
}

export interface ResponseData {
  status: number;
  headers: KvEntry[];
  durationMs: number;
  sizeBytes: number;
  bodyText: string | null;
  bodyBase64: string | null;
  contentType: string | null;
  tooLarge: boolean;
}

/** A sent request as kept in history.json (request is unsubstituted). */
export interface HistoryEntry {
  id: string;
  timestampMs: number;
  request: ApiRequest;
  response: ResponseData;
}
