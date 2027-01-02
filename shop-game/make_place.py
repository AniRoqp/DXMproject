# SPDX-FileCopyrightText: 2027 AniRoqp
# SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0
"""Puts the scripts into a place file that Roblox Studio can open and publish.

    python shop-game/make_place.py "DXMproject Shop.rbxlx"
"""

import sys
from itertools import count
from pathlib import Path
from xml.sax.saxutils import escape

HERE = Path(__file__).parent
numbers = count()


def item(kind, name, inside="", **props):
    rows = [f'<string name="Name">{escape(name)}</string>']
    for key, value in props.items():
        if isinstance(value, bool):
            rows.append(f'<bool name="{key}">{str(value).lower()}</bool>')
        else:
            rows.append(f'<string name="{key}">{escape(value)}</string>')
    return f'<Item class="{kind}" referent="R{next(numbers)}"><Properties>{"".join(rows)}</Properties>{inside}</Item>\n'


def script(kind, name, file):
    source = (HERE / file).read_text(encoding="utf-8")
    assert "]]>" not in source
    made = item(kind, name)
    return made.replace("</Properties>", f'<ProtectedString name="Source"><![CDATA[{source}]]></ProtectedString></Properties>')


place = "".join([
    # Without third-party sales Roblox would only sell what the owner of the game made.
    item("Workspace", "Workspace", AllowThirdPartySales=True),
    item("Lighting", "Lighting", TimeOfDay="00:00:00"),
    # Only the screen matters. Without characters the shop is there sooner.
    item("Players", "Players", CharacterAutoLoads=False),
    item("ReplicatedStorage", "ReplicatedStorage", script("ModuleScript", "Wares", "wares.luau")),
    item("ServerScriptService", "ServerScriptService", script("Script", "Shop", "server.luau")),
    item("StarterPlayer", "StarterPlayer", item("StarterPlayerScripts", "StarterPlayerScripts", script("LocalScript", "ShopScreen", "client.luau"))),
])
Path(sys.argv[1]).write_text(f'<roblox version="4">\n{place}</roblox>\n', encoding="utf-8", newline="\n")
