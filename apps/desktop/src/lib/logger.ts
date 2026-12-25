import { createPinoLogger } from "@bigleaf/logger";
import { env } from "@/env";

export const logger = createPinoLogger({
  serviceName: "bigleaf",
  level: env.DEV ? "debug" : "info",
});
