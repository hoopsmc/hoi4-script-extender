local window = "countrypoliticsview"
local button = hoi4.element(window, "my_button")

local function show_debt()
    local debt = hoi4.element(window, "my_debt")
    local amount = hoi4.get("my_debt", 20)
    debt:set_text("Debt " .. tostring(amount))
    debt:set_visible(amount > 0)
end

hoi4.on_open(window, show_debt)
button:on("click", function(ui)
    hoi4.effect.add_political_power(-10)
    hoi4.set("my_debt", math.max(0, hoi4.get("my_debt", 20) - 10))
    ui.element:set_picture("GFX_my_button_used")
    show_debt()
end)
button:on("hover", function() hoi4.set("my_hover", 1) end)
button:on("wheel", function(ui) hoi4.set("my_wheel", ui.wheel) end)
hoi4.hotkey("ctrl+shift+m", function() hoi4.effect.add_political_power(10) end, {window = window})
