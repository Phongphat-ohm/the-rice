import { createHttpTransport } from "./transport/httpTransport";
import { isTauriRuntime } from "./transport/runtime";
import { createTauriTransport } from "./transport/tauriTransport";
import type { ApiTransport } from "./transport/types";

export type { ApiTransport, RuntimeCapabilities, WebConfigPayload } from "./transport/types";
export {
  getCapabilities,
  getWebApiBaseUrl,
  isTauriRuntime,
  setWebApiBaseUrl,
  useCapabilities,
} from "./transport/runtime";
export { getWebAccessToken } from "./transport/httpTransport";

const activeTransport: ApiTransport = isTauriRuntime()
  ? createTauriTransport()
  : createHttpTransport();

export const api: ApiTransport = activeTransport;
