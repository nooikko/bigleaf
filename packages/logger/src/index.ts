import pino from "pino";

export type LogLevel = "fatal" | "error" | "warn" | "info" | "debug" | "trace";

export interface CreateLoggerOptions {
  /** Identifies the emitting service/component in every log line. */
  serviceName: string;
  /** Minimum level to emit. Defaults to "info". */
  level?: LogLevel;
  /** Human-readable pretty output (Node only — ignored in the browser build). */
  pretty?: boolean;
}

export type AppLogger = ReturnType<typeof pino>;

/**
 * Creates a structured pino logger. All application logging must go through
 * this helper rather than `console.*` so output stays structured and
 * level-aware across both the Node and webview (browser) runtimes.
 */
export const createPinoLogger = (options: CreateLoggerOptions): AppLogger => {
  const { serviceName, level = "info", pretty = false } = options;

  const baseOptions = {
    name: serviceName,
    level,
    base: { service: serviceName },
  };

  if (pretty) {
    return pino({
      ...baseOptions,
      transport: {
        target: "pino-pretty",
        options: { colorize: true, translateTime: "SYS:standard" },
      },
    });
  }

  return pino(baseOptions);
};
