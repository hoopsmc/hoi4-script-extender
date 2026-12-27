"""Generate HOI4 country effects and hidden events for moving lights."""
import argparse
from pathlib import Path
import re
import tempfile


FEATURE = "hse_feature_ground_wave"
SPREAD = "hse_feature_ground_spread"
COLOURS = "red blue gold green violet white".split()
MILLISECONDS = (250, 500, 750, 1000, 1500, 2000, 3000, 4000)


def block(key, *parts):
    body = "\n".join("\t" + line for part in parts for line in part.splitlines())
    return f"{key} = {{\n{body}\n}}"


def spread(name, colour, strength, hours, states):
    # All flags receive the same campaign timestamp. No queued events survive
    # a stop and the emitting country need not remain on the map.
    route = f"hse_spread_{name}"
    start = [f"set_global_flag = {route}"]
    stop = [f"clr_global_flag = {route}"]
    for i, state in enumerate(states):
        flag = f"hse_ground_spread_{colour}_{hours}_{i}_{name}"
        start.append(block(state, f"set_state_flag = {{ flag = {flag} value = {strength} }}"))
        stop.append(block(state, f"clr_state_flag = {flag}"))
    limit = block("limit", f"{SPREAD} = yes", f"NOT = {{ has_global_flag = {route} }}")
    begin = block(route + "_start", block("if", limit, *start))
    end = block(route + "_stop", *stop)
    return {f"common/scripted_effects/{route}.txt": f"{begin}\n\n{end}\n"}


def generate(name, colour, strength, unit, step, states):
    route = f"hse_wave_{name}"
    pending = f"hse_pending_wave_{name}"
    enabled = f"{FEATURE} = yes"
    active = f"has_global_flag = {route}"
    hours = unit == "hours"
    prefix = f"hse_ground_wave_{colour}_" + ("0_1_" if hours else f"{step}_{len(states)}_")

    def flag(i):
        return f"{prefix}{0 if hours else i}_{name}"

    def light(i):
        return block(states[i], f"set_state_flag = {{ flag = {flag(i)} value = {strength} }}")

    def clear(i):
        return block(states[i], f"clr_state_flag = {flag(i)}")

    result = {}
    indices = range(len(states))
    start = [f"set_global_flag = {route}"]
    if hours:
        # A stopped event can still be in the queue. Reuse its due time on restart.
        queue = f"country_event = {{ id = {route}.1 hours = {step} }}"
        start += [light(0), block("if", f"limit = {{ NOT = {{ has_global_flag = {pending} }} }}",
                                  f"set_global_flag = {pending}", queue)]
        moves = [block("if" if i == 0 else "else_if",
                       f"limit = {{ {states[i]} = {{ has_state_flag = {flag(i)} }} }}",
                       clear(i), light((i + 1) % len(states))) for i in indices]
        tick = block("if", block("limit", active, enabled), *moves, queue)
        end = block("else", f"clr_global_flag = {pending}", f"{route}_stop = yes")
        event = block("country_event", f"id = {route}.1", "hidden = yes", "is_triggered_only = yes",
                      block("immediate", tick, end))
        result[f"events/{route}.txt"] = f"add_namespace = {route}\n\n{event}\n"
    else:
        start.extend(light(i) for i in indices)

    begin = block(f"{route}_start", block("if", block("limit", enabled, f"NOT = {{ {active} }}"), *start))
    stop = block(f"{route}_stop", f"clr_global_flag = {route}", *(clear(i) for i in indices))
    result[f"common/scripted_effects/{route}.txt"] = f"{begin}\n\n{stop}\n"
    return result


def files(recipe):
    output = {}
    header = False
    names = set()
    for line, raw in enumerate(recipe.splitlines(), 1):
        def require(condition, message):
            if not condition:
                raise ValueError(f"line {line}: {message}")

        words = raw.partition("#")[0].split()
        if not words:
            continue
        if not header:
            require(words == ["waves", "1"], "expected waves 1")
            header = True
            continue
        require(words[0] in ("wave", "spread") and 8 <= len(words) <= 38,
                "expected wave or spread, NAME COLOUR STRENGTH UNIT STEP and 2 to 32 states")
        kind, name, colour, power, unit, interval, *states = words
        require(re.fullmatch(r"[a-z][a-z0-9_]{0,31}", name), "invalid route name")
        require(name not in names, f"duplicate route {name}")
        names.add(name)
        require(colour in COLOURS, "unknown colour")
        require(re.fullmatch(r"[2-9]0", power), "strength must be 20 to 90 in steps of 10")
        require(all(re.fullmatch("[1-9][0-9]{0,4}", n) for n in [interval, *states]),
                "use positive decimal numbers without leading zeros")
        step = int(interval)
        require(len(set(states)) == len(states) and all(int(s) < 20000 for s in states),
                "use distinct state IDs from 1 to 19999")
        if kind == "spread":
            require((unit == "days" and step <= 30) or (unit == "hours" and 2 <= step <= 720),
                    "expected days 1 to 30 or hours 2 to 720")
            feature = SPREAD
            output.update(spread(name, colour, power, step * (24 if unit == "days" else 1), states))
        else:
            require((unit == "hours" and step <= 720) or (unit == "ms" and step in MILLISECONDS),
                    f"expected hours 1 to 720 or ms from {MILLISECONDS}")
            feature = FEATURE
            output.update(generate(name, colour, power, unit, step, states))
        output[f"common/scripted_triggers/{feature}.txt"] = (
            f"{feature} = {{ hidden_trigger = {{ always = no }} }}\n")
    if not names:
        raise ValueError("expected waves 1 and at least one route")
    return output


def build(recipe, out):
    generated = files(recipe)
    if out.exists() or out.is_symlink():
        raise FileExistsError("choose a new output directory")
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out.parent, prefix=".waves-") as work:
        staging = Path(work) / "scripts"
        for path, text in generated.items():
            dest = staging / path
            dest.parent.mkdir(parents=True, exist_ok=True)
            with dest.open("x", encoding="utf-8", newline="\n") as stream:
                stream.write(text)
        staging.rename(out)
    return len(generated)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("recipe", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    try:
        count = build(args.recipe.read_text(encoding="utf-8-sig"), args.out)
    except (OSError, ValueError) as error:
        parser.error(str(error))
    print(f"Wrote {count} files to {args.out}")


if __name__ == "__main__":
    main()
