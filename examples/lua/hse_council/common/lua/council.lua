-- The council: three pieces of logic that take pages in plain script.
-- Script calls them by name: lua = "council.reward"
council = {}

local function clamp(value, least, most)
    return math.max(least, math.min(most, value))
end

-- 1. A reward that depends on several things at once.
-- Peaceful, stable countries with a good industry get most. Each earlier visit halves it.
local function reward()
    local factories = hoi4.get("num_of_factories")
    local stability = hoi4.get("stability")
    local visits = hoi4.get("hse_council_visits")
    local power = 30 + 0.6 * factories + 80 * clamp(stability - 0.4, 0, 0.5)
    if hoi4.trigger.has_war(true) then
        power = power * 0.5
    end
    for _ = 1, visits do
        power = power / 2
    end
    return math.floor(clamp(power, 5, 150))
end

function council.reward()
    local power = reward()
    hoi4.effect.add_political_power(power)
    if power >= 60 then
        hoi4.effect.add_stability(0.02)
    end
    hoi4.set("hse_council_reward", power)
    hoi4.set("hse_council_visits", hoi4.get("hse_council_visits") + 1)
end

-- A trigger: the council meets only while it still has something to give.
function council.worth_it()
    hoi4.tooltip("hse_council_worth_it_tt")
    return reward() > 5
end

-- 2. A rival that picks its victim by a score instead of at random.
local WEIGHTS = { weaker = 60, richer = 1.5, unstable = 40, at_war = 25, friends = -15 }

local function score(own_army)
    local army = hoi4.get("num_divisions")
    local points = WEIGHTS.weaker * clamp(1 - army / math.max(own_army, 1), -1, 1)
    points = points + WEIGHTS.richer * hoi4.get("num_of_factories")
    points = points + WEIGHTS.unstable * (1 - hoi4.get("stability"))
    if hoi4.trigger.has_war(true) then
        points = points + WEIGHTS.at_war
    end
    if hoi4.trigger.is_in_faction(true) then
        points = points + WEIGHTS.friends * hoi4.get("num_faction_members")
    end
    return points
end

function council.rival()
    hoi4.tooltip("hse_council_rival_tt")
    local army = hoi4.get("num_divisions")
    local best, most
    hoi4.each("neighbor_country", "NOT = { is_in_faction_with = ROOT } NOT = { is_subject_of = ROOT }", function()
        local points = score(army) + hoi4.random(10)
        if not most or points > most then
            best, most = hoi4.country("THIS"), points
        end
    end)
    if best then
        hoi4.set("hse_council_target", best)
        hoi4.set("hse_council_points", most)
        hoi4.effect.add_ai_strategy { type = "antagonize", id = best, value = 100 }
    end
end

-- 3. The three owned states that need help most, each compared with the others.
-- Plain script needs an array, a second array, a loop in a loop and temporary variables for this.
function council.help()
    local states = {}
    hoi4.each("owned_state", "is_controlled_by = ROOT", function()
        local people = hoi4.get("state_population_k")
        local works = hoi4.get("arms_factory_level") + hoi4.get("industrial_complex_level")
        local roads = hoi4.get("infrastructure_level")
        states[#states + 1] = { id = hoi4.state("THIS"), need = people / (100 * (1 + works) * (1 + roads)) }
    end)
    table.sort(states, function(a, b) return a.need > b.need end)
    for place = 1, math.min(3, #states) do
        hoi4.scope(states[place].id, function()
            -- A name as the value stores the state itself, so that a text can show its name.
            hoi4.set("PREV.hse_council_state_" .. place, "THIS")
            hoi4.effect.add_extra_state_shared_building_slots(1)
        end)
    end
end
