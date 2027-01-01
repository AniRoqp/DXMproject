--!strict
-- SPDX-FileCopyrightText: 2027 AniRoqp
-- SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0
--
-- Offers what a player came for. DXMproject starts this game with launch data such as "a16630147" (an
-- item) or "b182" (a bundle). Roblox itself shows the price, asks the player and takes the Robux.

local MarketplaceService = game:GetService("MarketplaceService")
local Players = game:GetService("Players")
local ReplicatedStorage = game:GetService("ReplicatedStorage")

-- A player can't make more windows pop up than this, in seconds.
local PAUSE = 1

local buy = Instance.new("RemoteEvent")
buy.Name = "Buy"
buy.Parent = ReplicatedStorage

local done = Instance.new("RemoteEvent")
done.Name = "Done"
done.Parent = ReplicatedStorage

-- Both come from outside: launch data is part of a link, and a remote event of the player's computer.
local function read(what: unknown): (string?, number?)
	if type(what) ~= "string" or #what > 20 then
		return nil, nil
	end
	local kind, digits = string.match(what, "^([ab])(%d+)$")
	return kind, tonumber(digits)
end

local function welcome(player: Player)
	local data = player:GetJoinData().LaunchData
	if read(data) then
		player:SetAttribute("Offer", data)
	end
end

local asked: { [Player]: number } = {}

buy.OnServerEvent:Connect(function(player: Player, what: unknown)
	local kind, id = read(what)
	local now = os.clock()
	if not kind or not id or now - (asked[player] or -PAUSE) < PAUSE then
		return
	end
	asked[player] = now
	if kind == "b" then
		MarketplaceService:PromptBundlePurchase(player, id)
	else
		MarketplaceService:PromptPurchase(player, id)
	end
end)

MarketplaceService.PromptPurchaseFinished:Connect(function(player, id, bought)
	done:FireClient(player, "a" .. id, bought)
end)
MarketplaceService.PromptBundlePurchaseFinished:Connect(function(player, id, bought)
	done:FireClient(player :: Player, "b" .. id, bought)
end)

Players.PlayerAdded:Connect(welcome)
Players.PlayerRemoving:Connect(function(player)
	asked[player] = nil
end)
for _, player in Players:GetPlayers() do
	welcome(player)
end
