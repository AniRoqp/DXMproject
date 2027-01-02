--!strict
-- SPDX-FileCopyrightText: 2027 AniRoqp
-- SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0
--
-- What the two scripts call the things they sell: "a16630147" is an item, "b182" a bundle, and
-- "a16630147.b182" both. DXMproject writes the numbers in base 36 and puts a "~" in front, as there is
-- little room in the launch data of a game: "~a9wfwj.b52".

export type Ware = { Id: number, Bundle: boolean }

local Wares = {}

-- Roblox sells no more than this in one window.
Wares.Most = 20

function Wares.name(ware: Ware): string
	return (if ware.Bundle then "b" else "a") .. ware.Id
end

function Wares.names(wares: { Ware }): string
	local names = {}
	for i, ware in wares do
		names[i] = Wares.name(ware)
	end
	return table.concat(names, ".")
end

-- Nothing at all unless everything in it makes sense, as it may come from anybody.
function Wares.read(what: unknown): { Ware }
	if type(what) ~= "string" or #what > 400 then
		return {}
	end
	local short = string.sub(what, 1, 1) == "~"
	local wares: { Ware } = {}
	for _, one in string.split(if short then string.sub(what, 2) else what, ".") do
		local kind, digits = string.match(one, "^([ab])(%w+)$")
		local id = if digits and #digits <= 16 then tonumber(digits, if short then 36 else 10) else nil
		if not id or id < 1 or id > 2 ^ 53 or #wares == Wares.Most then
			return {}
		end
		table.insert(wares, { Id = id, Bundle = kind == "b" })
	end
	return wares
end

return Wares
