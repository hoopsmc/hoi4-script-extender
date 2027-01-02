-- Take one step toward the target. A ward keeps the monster out.
function road(from, target, ward)
    local route = hoi4.path(from, target, function(state)
        if state == ward then return nil end
        return 1
    end)
    if not route then return nil end
    return route[2] or from
end
