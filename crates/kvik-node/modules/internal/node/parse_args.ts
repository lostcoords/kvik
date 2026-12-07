/**
 * Node-compatible `util.parseArgs` implementation supporting long/short options, short option groups, `--no-` negation,
 * `multiple`, `default`, `strict`, `allowPositionals`, and `tokens`.
 */

import { coded, invalidArgType, invalidArgValue } from "kvik:internal/node/errors";

/** Option descriptor accepted in `parseArgs({ options })`. */
export interface ParseArgsOptionConfig {
  type: "string" | "boolean";
  multiple?: boolean;
  short?: string;
  default?: string | boolean | string[] | boolean[];
}

/** Configuration accepted by `parseArgs`. */
export interface ParseArgsConfig {
  args?: string[];
  options?: Record<string, ParseArgsOptionConfig>;
  strict?: boolean;
  allowPositionals?: boolean;
  allowNegative?: boolean;
  tokens?: boolean;
}

/** Token emitted when `tokens: true` is passed to `parseArgs`. */
export type ParseArgsToken =
  | {
      kind: "option";
      name: string;
      rawName: string;
      index: number;
      value: string | undefined;
      inlineValue: boolean | undefined;
    }
  | { kind: "positional"; index: number; value: string }
  | { kind: "option-terminator"; index: number };

/** Return value of `parseArgs`. */
export interface ParseArgsResult {
  values: Record<string, string | boolean | (string | boolean)[] | undefined>;
  positionals: string[];
  tokens?: ParseArgsToken[];
}

/** Validate `options` config and build a lookup table from short flag to long option name. */
function buildOptionMap(options: Record<string, ParseArgsOptionConfig>): Map<string, string> {
  const shorts = new Map<string, string>();
  for (const [name, config] of Object.entries(options)) {
    if (config === null || typeof config !== "object") {
      throw invalidArgType(`options.${name}`, "of type object", config);
    }
    if (config.type !== "string" && config.type !== "boolean") {
      throw invalidArgValue(`options.${name}.type`, config.type, "must be 'string' or 'boolean'");
    }
    if (config.multiple !== undefined && typeof config.multiple !== "boolean") {
      throw invalidArgType(`options.${name}.multiple`, "of type boolean", config.multiple);
    }
    if (config.short !== undefined) {
      if (typeof config.short !== "string") {
        throw invalidArgType(`options.${name}.short`, "of type string", config.short);
      }
      if (config.short.length !== 1) {
        throw invalidArgValue(`options.${name}.short`, config.short, "must be a single character");
      }
      shorts.set(config.short, name);
    }
    if (config.default !== undefined) validateDefault(name, config);
  }
  return shorts;
}

/** Validate the `default` property of an option descriptor. */
function validateDefault(name: string, config: ParseArgsOptionConfig): void {
  const expected = config.type;
  if (config.multiple) {
    if (!Array.isArray(config.default)) {
      throw invalidArgType(`options.${name}.default`, "an instance of Array", config.default);
    }
    for (const item of config.default) {
      if (typeof item !== expected) {
        throw invalidArgType(`options.${name}.default`, `of type ${expected}`, item);
      }
    }
  } else if (typeof config.default !== expected) {
    throw invalidArgType(`options.${name}.default`, `of type ${expected}`, config.default);
  }
}

/** Store a parsed option value into `values`, handling `multiple` arrays. */
function storeValue(
  values: Record<string, string | boolean | (string | boolean)[] | undefined>,
  name: string,
  value: string | boolean,
  multiple: boolean,
): void {
  if (multiple) {
    const list = values[name];
    if (Array.isArray(list)) list.push(value);
    else values[name] = [value];
  } else {
    values[name] = value;
  }
}

/** Whether `value` looks like another CLI option rather than an unambiguous option argument. */
function isOptionLike(value: string): boolean {
  return value.length > 1 && value.startsWith("-");
}

/** Parse command-line arguments according to `config`, matching Node's `util.parseArgs`. */
export function parseArgs(config: ParseArgsConfig = {}): ParseArgsResult {
  if (config === null || typeof config !== "object") {
    throw invalidArgType("config", "of type object", config);
  }
  const proc = (globalThis as { process?: { argv?: string[] } }).process;
  const args = config.args ?? proc?.argv?.slice(2) ?? [];
  if (!Array.isArray(args)) throw invalidArgType("args", "an instance of Array", args);
  for (let i = 0; i < args.length; i++) {
    if (typeof args[i] !== "string") throw invalidArgType(`args[${i}]`, "of type string", args[i]);
  }

  const strict = config.strict ?? true;
  if (typeof strict !== "boolean") throw invalidArgType("strict", "of type boolean", strict);
  const allowPositionals = config.allowPositionals ?? !strict;
  if (typeof allowPositionals !== "boolean") {
    throw invalidArgType("allowPositionals", "of type boolean", allowPositionals);
  }
  const allowNegative = config.allowNegative ?? false;
  if (typeof allowNegative !== "boolean") throw invalidArgType("allowNegative", "of type boolean", allowNegative);
  const returnTokens = config.tokens ?? false;
  if (typeof returnTokens !== "boolean") throw invalidArgType("tokens", "of type boolean", returnTokens);

  const options = config.options ?? {};
  if (options === null || typeof options !== "object") throw invalidArgType("options", "of type object", options);
  const shorts = buildOptionMap(options);

  const values = Object.create(null) as Record<string, string | boolean | (string | boolean)[] | undefined>;
  const positionals: string[] = [];
  const tokens: ParseArgsToken[] = [];

  for (let index = 0; index < args.length; index++) {
    const arg = args[index] as string;
    if (arg === "--") {
      tokens.push({ kind: "option-terminator", index });
      for (let rest = index + 1; rest < args.length; rest++) {
        const value = args[rest] as string;
        if (!allowPositionals) {
          throw coded(
            TypeError,
            "ERR_PARSE_ARGS_UNEXPECTED_POSITIONAL",
            `Unexpected argument '${value}'. This command does not take positional arguments`,
          );
        }
        positionals.push(value);
        tokens.push({ kind: "positional", index: rest, value });
      }
      break;
    }

    if (arg.startsWith("--")) {
      const eq = arg.indexOf("=", 3);
      const rawName = eq === -1 ? arg : arg.slice(0, eq);
      const inline = eq === -1 ? undefined : arg.slice(eq + 1);
      const rawLong = rawName.slice(2);

      let longName = rawLong;
      let negated = false;
      if (allowNegative && inline === undefined && rawLong.startsWith("no-") && !Object.hasOwn(options, rawLong)) {
        const candidate = rawLong.slice(3);
        const candidateConfig = Object.hasOwn(options, candidate) ? options[candidate] : undefined;
        if (candidateConfig?.type === "boolean" || !strict) {
          longName = candidate;
          negated = true;
        }
      }

      const known = Object.hasOwn(options, longName) ? options[longName] : undefined;
      if (known === undefined) {
        if (strict) {
          throw coded(
            TypeError,
            "ERR_PARSE_ARGS_UNKNOWN_OPTION",
            `Unknown option '${rawName}'. To specify a positional argument starting with a '-', place it at the end of the command after '--', as in '-- "${rawName}"'`,
          );
        }
        const value = negated ? false : (inline ?? true);
        storeValue(values, longName, value, false);
        tokens.push({
          kind: "option",
          name: longName,
          rawName,
          index,
          value: inline,
          inlineValue: inline !== undefined ? true : undefined,
        });
        continue;
      }

      if (known.type === "boolean" || negated) {
        if (inline !== undefined) {
          if (strict) {
            throw coded(
              TypeError,
              "ERR_PARSE_ARGS_INVALID_OPTION_VALUE",
              `Option '${rawName}' does not take an argument`,
            );
          }
          storeValue(values, longName, inline, Boolean(known.multiple));
          tokens.push({ kind: "option", name: longName, rawName, index, value: inline, inlineValue: true });
        } else {
          storeValue(values, longName, !negated, Boolean(known.multiple));
          tokens.push({ kind: "option", name: longName, rawName, index, value: undefined, inlineValue: undefined });
        }
      } else {
        if (inline !== undefined) {
          storeValue(values, longName, inline, Boolean(known.multiple));
          tokens.push({ kind: "option", name: longName, rawName, index, value: inline, inlineValue: true });
        } else if (index + 1 >= args.length) {
          if (strict) {
            throw coded(TypeError, "ERR_PARSE_ARGS_INVALID_OPTION_VALUE", `Option '${rawName}' argument missing`);
          }
          storeValue(values, longName, true, Boolean(known.multiple));
          tokens.push({ kind: "option", name: longName, rawName, index, value: undefined, inlineValue: undefined });
        } else {
          const next = args[index + 1] as string;
          if (strict && isOptionLike(next)) {
            throw coded(
              TypeError,
              "ERR_PARSE_ARGS_INVALID_OPTION_VALUE",
              `Option '${rawName}' argument is ambiguous.\nDid you forget to specify the option argument for '${rawName}'?\nTo specify an option argument starting with a dash use '${rawName}=${next}'.`,
            );
          }
          index += 1;
          storeValue(values, longName, next, Boolean(known.multiple));
          tokens.push({ kind: "option", name: longName, rawName, index: index - 1, value: next, inlineValue: false });
        }
      }
      continue;
    }

    if (arg.startsWith("-") && arg.length > 1) {
      for (let pos = 1; pos < arg.length; pos++) {
        const ch = arg[pos] as string;
        const rawName = `-${ch}`;
        const longName = shorts.get(ch);
        const known = longName !== undefined ? options[longName] : undefined;
        if (known === undefined || longName === undefined) {
          if (strict) {
            throw coded(
              TypeError,
              "ERR_PARSE_ARGS_UNKNOWN_OPTION",
              `Unknown option '${rawName}'. To specify a positional argument starting with a '-', place it at the end of the command after '--', as in '-- "${rawName}"'`,
            );
          }
          storeValue(values, ch, true, false);
          tokens.push({ kind: "option", name: ch, rawName, index, value: undefined, inlineValue: undefined });
          continue;
        }

        if (known.type === "boolean") {
          storeValue(values, longName, true, Boolean(known.multiple));
          tokens.push({ kind: "option", name: longName, rawName, index, value: undefined, inlineValue: undefined });
        } else {
          const rest = arg.slice(pos + 1);
          if (rest.length > 0) {
            storeValue(values, longName, rest, Boolean(known.multiple));
            tokens.push({ kind: "option", name: longName, rawName, index, value: rest, inlineValue: true });
          } else if (index + 1 >= args.length) {
            if (strict) {
              throw coded(TypeError, "ERR_PARSE_ARGS_INVALID_OPTION_VALUE", `Option '${rawName}' argument missing`);
            }
            storeValue(values, longName, true, Boolean(known.multiple));
            tokens.push({ kind: "option", name: longName, rawName, index, value: undefined, inlineValue: undefined });
          } else {
            const next = args[index + 1] as string;
            if (strict && isOptionLike(next)) {
              throw coded(
                TypeError,
                "ERR_PARSE_ARGS_INVALID_OPTION_VALUE",
                `Option '${rawName}' argument is ambiguous.\nDid you forget to specify the option argument for '${rawName}'?\nTo specify an option argument starting with a dash use '${rawName}${next}'.`,
              );
            }
            index += 1;
            storeValue(values, longName, next, Boolean(known.multiple));
            tokens.push({
              kind: "option",
              name: longName,
              rawName,
              index: index - 1,
              value: next,
              inlineValue: false,
            });
          }
          break;
        }
      }
      continue;
    }

    if (!allowPositionals) {
      throw coded(
        TypeError,
        "ERR_PARSE_ARGS_UNEXPECTED_POSITIONAL",
        `Unexpected argument '${arg}'. This command does not take positional arguments`,
      );
    }
    positionals.push(arg);
    tokens.push({ kind: "positional", index, value: arg });
  }

  for (const [name, optionConfig] of Object.entries(options)) {
    if (optionConfig.default !== undefined && values[name] === undefined) {
      values[name] = Array.isArray(optionConfig.default) ? [...optionConfig.default] : optionConfig.default;
    }
  }

  return returnTokens ? { values, positionals, tokens } : { values, positionals };
}
