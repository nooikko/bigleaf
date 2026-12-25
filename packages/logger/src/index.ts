import pino from "pino";

export type LogLevel = "fatal" | "error" | "warn" | "info" | "debug" | "trace";

export interface CreateLoggerOptions {
  /** Identifies the emitting service/component in every log line. */
  serviceName: string;
  /** Minimum level to emit. Defaults to "info". */
  level?: LogLevel;
}

export type AppLogger = ReturnType<typeof pino>;

/**
 * Creates a structured pino logger. All application logging must go through
 * this helper rather than `console.*` so output stays structured and
 * level-aware.
 */
export const createPinoLogger = (options: CreateLoggerOptions): AppLogger => {
  const { serviceName, level = "info" } = options;

  return pino({ name: serviceName, level, base: { service: serviceName } });
};
