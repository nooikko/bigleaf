import { createPinoLogger } from "@nok/logger";
import { env } from "@/env";

export const logger = createPinoLogger({
  serviceName: "nok-desktop",
  level: env.DEV ? "debug" : "info",
});
