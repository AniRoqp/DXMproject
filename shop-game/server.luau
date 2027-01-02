--!strict
-- SPDX-FileCopyrightText: 2027 AniRoqp
-- SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0
--
-- Offers what a player came for, which is in the launch data that DXMproject starts this game with.
-- Roblox itself shows the prices, asks the player and takes the Robux.

local MarketplaceService = game:GetService("MarketplaceService")
local Players = game:GetService("Players")
local ReplicatedStorage = game:GetService("ReplicatedStorage")

local Wares = require(ReplicatedStorage:WaitForChild("Wares") :: ModuleScript)

-- A player can't make more windows pop up than this, in seconds.
local PAUSE = 1

local buy = Instance.new("RemoteEvent")
buy.Name = "Buy"
buy.Parent = ReplicatedStorage

local done = Instance.new("RemoteEvent")
done.Name = "Done"
done.Parent = ReplicatedStorage

local function welcome(player: Player)
	local data = player:GetJoinData().LaunchData
	local wares = Wares.read(data)
	if #wares > 0 then
		player:SetAttribute("Offer", Wares.names(wares))
	end
end

local asked: { [Player]: number } = {}

-- Roblox shows one window for all of them. One alone gets the usual window, with more about it.
local function offer(player: Player, wares: { Wares.Ware })
	local first = wares[1]
	if #wares > 1 then
		local lines = {}
		for i, ware in wares do
			local kind = if ware.Bundle then Enum.MarketplaceProductType.AvatarBundle else Enum.MarketplaceProductType.AvatarAsset
			lines[i] = { Type = kind, Id = tostring(ware.Id) }
		end
		MarketplaceService:PromptBulkPurchase(player, lines, {})
	elseif first.Bundle then
		MarketplaceService:PromptBundlePurchase(player, first.Id)
	else
		MarketplaceService:PromptPurchase(player, first.Id)
	end
end

buy.OnServerEvent:Connect(function(player: Player, what: unknown)
	local wares = Wares.read(what)
	local now = os.clock()
	if #wares == 0 or now - (asked[player] or -PAUSE) < PAUSE then
		return
	end
	asked[player] = now
	offer(player, wares)
end)

MarketplaceService.PromptPurchaseFinished:Connect(function(player, id, bought)
	done:FireClient(player, "a" .. id, bought)
end)
MarketplaceService.PromptBundlePurchaseFinished:Connect(function(player, id, bought)
	done:FireClient(player :: Player, "b" .. id, bought)
end)
MarketplaceService.PromptBulkPurchaseFinished:Connect(function(player, _, results)
	for _, line in results and results.Items or {} do
		local has = line.status == Enum.MarketplaceItemPurchaseStatus.Success
			or line.status == Enum.MarketplaceItemPurchaseStatus.AlreadyOwned
		local kind = if line.type == Enum.MarketplaceProductType.AvatarBundle then "b" else "a"
		done:FireClient(player :: Player, kind .. line.id, has)
	end
end)

Players.PlayerAdded:Connect(welcome)
Players.PlayerRemoving:Connect(function(player)
	asked[player] = nil
end)
for _, player in Players:GetPlayers() do
	welcome(player)
end
