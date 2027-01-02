--!strict
-- SPDX-FileCopyrightText: 2027 AniRoqp
-- SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0
--
-- The screen of the shop: what the player came for, a search, and what Roblox's Marketplace has.

local AvatarEditorService = game:GetService("AvatarEditorService")
local Players = game:GetService("Players")
local ReplicatedStorage = game:GetService("ReplicatedStorage")
local StarterGui = game:GetService("StarterGui")

local Wares = require(ReplicatedStorage:WaitForChild("Wares") :: ModuleScript)

local player = Players.LocalPlayer
local buy = ReplicatedStorage:WaitForChild("Buy") :: RemoteEvent
local done = ReplicatedStorage:WaitForChild("Done") :: RemoteEvent

local ROBUX = utf8.char(0xE002)
local BACK = Color3.fromRGB(11, 15, 24)
local CARD = Color3.fromRGB(28, 36, 50)
local BLUE = Color3.fromRGB(0, 110, 230)
local TEXT = Color3.fromRGB(240, 244, 250)
local MUTED = Color3.fromRGB(150, 160, 178)
local GREEN = Color3.fromRGB(50, 215, 96)
local BOLD = Font.fromEnum(Enum.Font.BuilderSansBold)
local PLAIN = Font.fromEnum(Enum.Font.BuilderSansMedium)

type Item = { Id: number, ItemType: string, Name: string, Price: number?, CreatorName: string? }

-- ---- Pieces of the screen ----

local function make(class: string, parent: Instance?, props: { [string]: any }): any
	local it = Instance.new(class)
	for name, value in props do
		(it :: any)[name] = value
	end
	it.Parent = parent
	return it
end

local function round(it: GuiObject, radius: number)
	make("UICorner", it, { CornerRadius = UDim.new(0, radius) })
end

local function words(parent: Instance, text: string, size: number, color: Color3, props: { [string]: any }): TextLabel
	local label = make("TextLabel", nil, {
		BackgroundTransparency = 1,
		FontFace = BOLD,
		Text = text,
		TextColor3 = color,
		TextSize = size,
		TextTruncate = Enum.TextTruncate.AtEnd,
		TextXAlignment = Enum.TextXAlignment.Left,
	})
	for name, value in props do
		(label :: any)[name] = value
	end
	label.Parent = parent
	return label
end

local function button(parent: Instance, text: string, props: { [string]: any }): TextButton
	local it = make("TextButton", nil, {
		BackgroundColor3 = BLUE,
		FontFace = BOLD,
		Text = text,
		TextColor3 = Color3.new(1, 1, 1),
		TextSize = 17,
	})
	for name, value in props do
		(it :: any)[name] = value
	end
	round(it, 18)
	it.Parent = parent
	return it
end

-- There is nobody to chat with, and nothing to carry.
StarterGui:SetCoreGuiEnabled(Enum.CoreGuiType.All, false)
local screen = make("ScreenGui", player:WaitForChild("PlayerGui"), { Name = "Shop", ResetOnSpawn = false })
local page = make("Frame", screen, {
	AnchorPoint = Vector2.new(0.5, 0.5),
	BackgroundColor3 = BACK,
	BackgroundTransparency = 0.06,
	Position = UDim2.fromScale(0.5, 0.5),
	Size = UDim2.new(1, -24, 1, -24),
})
round(page, 24)
make("UISizeConstraint", page, { MaxSize = Vector2.new(980, 720) })
make("UIPadding", page, {
	PaddingBottom = UDim.new(0, 16),
	PaddingLeft = UDim.new(0, 20),
	PaddingRight = UDim.new(0, 20),
	PaddingTop = UDim.new(0, 14),
})

words(page, "DXMproject Shop", 24, TEXT, { Size = UDim2.new(1, 0, 0, 30) })
words(page, "Everything is sold by Roblox at its usual price. DXMproject gets a share of it.", 14, MUTED, {
	FontFace = PLAIN,
	Position = UDim2.fromOffset(0, 30),
	Size = UDim2.new(1, 0, 0, 18),
})

-- Comes up when the player came for more than one thing.
local all = button(page, "", {
	AnchorPoint = Vector2.new(1, 0),
	Position = UDim2.fromScale(1, 0),
	Size = UDim2.fromOffset(200, 34),
	Visible = false,
})

local field = make("TextBox", page, {
	BackgroundColor3 = CARD,
	ClearTextOnFocus = false,
	FontFace = PLAIN,
	PlaceholderColor3 = MUTED,
	PlaceholderText = "Search the Marketplace",
	Position = UDim2.fromOffset(0, 58),
	Size = UDim2.new(1, 0, 0, 40),
	Text = "",
	TextColor3 = TEXT,
	TextSize = 17,
	TextXAlignment = Enum.TextXAlignment.Left,
})
round(field, 20)
make("UIPadding", field, { PaddingLeft = UDim.new(0, 18), PaddingRight = UDim.new(0, 18) })

local list = make("ScrollingFrame", page, {
	AutomaticCanvasSize = Enum.AutomaticSize.Y,
	BackgroundTransparency = 1,
	BorderSizePixel = 0,
	CanvasSize = UDim2.new(),
	Position = UDim2.fromOffset(0, 110),
	ScrollBarThickness = 5,
	Size = UDim2.new(1, 0, 1, -110),
})
make("UIGridLayout", list, {
	CellPadding = UDim2.fromOffset(12, 12),
	CellSize = UDim2.fromOffset(166, 236),
	HorizontalAlignment = Enum.HorizontalAlignment.Center,
	SortOrder = Enum.SortOrder.LayoutOrder,
})
local note = words(page, "", 16, MUTED, {
	AnchorPoint = Vector2.new(0.5, 0.5),
	FontFace = PLAIN,
	Position = UDim2.fromScale(0.5, 0.6),
	Size = UDim2.new(1, -40, 0, 50),
	TextWrapped = true,
	TextXAlignment = Enum.TextXAlignment.Center,
})

-- ---- What is sold ----

local function key(item: Item): string
	return Wares.name({ Id = item.Id, Bundle = item.ItemType == "Bundle" })
end

local function picture(item: Item): string
	local kind = if item.ItemType == "Bundle" then "BundleThumbnail" else "Asset"
	return `rbxthumb://type={kind}&id={item.Id}&w=150&h=150`
end

-- The buttons on screen, so that one can say that its item was bought.
local buttons: { [string]: TextButton } = {}
local bought: { [string]: boolean } = {}

local function price(item: Item): string
	if bought[key(item)] then
		return "You have it"
	end
	return if item.Price and item.Price > 0 then `{ROBUX} {item.Price}` else "See the price"
end

local function card(item: Item, order: number)
	local frame = make("Frame", list, { BackgroundColor3 = CARD, LayoutOrder = order })
	round(frame, 16)
	make("ImageLabel", frame, {
		BackgroundTransparency = 1,
		Image = picture(item),
		Position = UDim2.fromOffset(18, 6),
		Size = UDim2.fromOffset(130, 130),
	})
	words(frame, item.Name, 15, TEXT, { Position = UDim2.fromOffset(12, 140), Size = UDim2.new(1, -24, 0, 20) })
	words(frame, if item.CreatorName then `By {item.CreatorName}` else "", 13, MUTED, {
		FontFace = PLAIN,
		Position = UDim2.fromOffset(12, 160),
		Size = UDim2.new(1, -24, 0, 18),
	})
	local offer = button(frame, price(item), { Position = UDim2.new(0, 10, 1, -46), Size = UDim2.new(1, -20, 0, 36) })
	buttons[key(item)] = offer
	offer.Activated:Connect(function()
		buy:FireServer(key(item))
	end)
end

-- What the player came for.
local offered: { Item } = {}

local function offer_all()
	local left, sum = {}, 0
	for _, item in offered do
		if not bought[key(item)] then
			table.insert(left, { Id = item.Id, Bundle = item.ItemType == "Bundle" })
			sum += item.Price or 0
		end
	end
	all.Visible = #left > 1
	all.Text = `Buy all {#left}  {ROBUX} {sum}`
	return left
end
all.Activated:Connect(function()
	buy:FireServer(Wares.names(offer_all()))
end)

done.OnClientEvent:Connect(function(what: string, yes: boolean)
	local offer = buttons[what]
	if yes then
		bought[what] = true
		if offer then
			offer.Text = "You have it"
			offer.BackgroundColor3 = GREEN
		end
		offer_all()
	end
end)

-- ---- Searching ----

-- Each search has a number. What an older one still brings is not wanted any more.
local search = 0

local function sold(item: any): boolean
	return item.Id ~= nil and type(item.Price) == "number" and item.Price > 0
end

local function show(text: string, first: { Item })
	search += 1
	local mine = search
	for _, child in list:GetChildren() do
		if child:IsA("Frame") then
			child:Destroy()
		end
	end
	table.clear(buttons)
	list.CanvasPosition = Vector2.zero
	note.Text = if #first > 0 then "" else "Loading..."
	local count = 0
	local shown: { [string]: boolean } = {}
	for i, item in first do
		shown[key(item)] = true
		card(item, i - 1000)
	end

	local params = CatalogSearchParams.new()
	params.SearchKeyword = text
	params.Limit = 30
	params.MinPrice = 1
	local ok, pages = pcall(function()
		return AvatarEditorService:SearchCatalogAsync(params)
	end)
	while ok and search == mine do
		for _, item in pages:GetCurrentPage() do
			if sold(item) and not shown[key(item)] then
				count += 1
				card(item, count)
			end
		end
		note.Text = ""
		-- The next page is for when the player gets near the end of this one.
		repeat
			list:GetPropertyChangedSignal("CanvasPosition"):Wait()
		until search ~= mine or list.CanvasPosition.Y + list.AbsoluteWindowSize.Y * 2 > list.AbsoluteCanvasSize.Y
		if search ~= mine or pages.IsFinished then
			break
		end
		ok = pcall(function()
			pages:AdvanceToNextPageAsync()
		end)
	end
	if search == mine and count == 0 and #first == 0 then
		note.Text = if ok then "Nothing found. Try other words." else "Roblox did not answer. Search again in a moment."
	end
end

field.FocusLost:Connect(function(enter: boolean)
	if enter then
		show(field.Text, {})
	end
end)

-- ---- What the player came for ----

local function details(wares: { Wares.Ware }): { Item }
	local known: { [string]: Item } = {}
	for _, bundle in { false, true } do
		local ids = {}
		for _, ware in wares do
			if ware.Bundle == bundle then
				table.insert(ids, ware.Id)
			end
		end
		if #ids > 0 then
			local kind = if bundle then Enum.AvatarItemType.Bundle else Enum.AvatarItemType.Asset
			local ok, found = pcall(function()
				return AvatarEditorService:GetBatchItemDetailsAsync(ids, kind)
			end)
			for _, item in if ok then found else {} do
				known[Wares.name({ Id = item.Id, Bundle = bundle })] = item
			end
		end
	end
	local items = {}
	for i, ware in wares do
		local kind = if ware.Bundle then "Bundle" else "Asset"
		items[i] = known[Wares.name(ware)] or { Id = ware.Id, ItemType = kind, Name = "What you chose" }
	end
	return items
end

if not game:IsLoaded() then
	game.Loaded:Wait()
end
local offer = player:GetAttribute("Offer")
if type(offer) == "string" then
	offered = details(Wares.read(offer))
	offer_all()
	task.spawn(show, "", offered)
	-- Roblox's own windows come up a moment after the game. Until then it drops what should open one.
	task.wait(2)
	buy:FireServer(offer)
else
	show("", {})
end
