-- Keep the largest connected part and list the breakaway regions.
-- Pass a list of state IDs or use the current country's land.
function split(states)
    if not states then
        states = {}
        hoi4.each("owned_state", function()
            states[#states + 1] = hoi4.state("THIS")
        end)
    end
    local regions = hoi4.regions(states)
    local heartland = table.remove(regions, 1)
    return heartland or {}, regions
end
