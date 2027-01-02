# DXMproject Shop

The Roblox game behind the **Buy** button of DXMproject's shop. Roblox pays the owner of a game a share of every avatar item sold in it, so a purchase made here supports DXMproject. The price is the usual one, and Roblox's own window asks the player before anything is paid.

ภาษาไทยอยู่[ด้านล่าง](#เปิดเกมร้านค้า)

## Put it online

The share goes to whoever owns the game, so sign in as **@aniro_qp**.

1. Make the place file, or use the one you already have:

   ```powershell
   python shop-game/make_place.py "DXMproject Shop.rbxlx"
   ```

2. Open it in Roblox Studio and choose **File → Publish to Roblox**. The name has to begin with `DXMproject Shop`, because that is how the program finds the game.
3. In **File → Experience Settings → Security**, turn on **Allow Third Party Sales**. Without it, Roblox refuses to sell items made by others.
4. Fill in the content questionnaire on [Creator Hub](https://create.roblox.com/dashboard/creations) and make the game public. Roblox asks for an account at least two days old and an age check. [More conditions](https://create.roblox.com/docs/production/publishing/publish-experiences-and-places) apply if players under 16 should be able to join.

If the game is online already, open the new file and choose **File → Publish to Roblox As**, then pick that game. An older one can sell only one item at a time.

That is all. Every copy of DXMproject looks for the game by itself and shows **Buy** from then on.

## What is paid

| Sold item | Share of the game's owner |
| --- | --- |
| Accessories, layered clothing, bodies and other 3D avatar items | 40% |
| Classic shirts, pants and T-shirts | 10% |

Roblox holds the Robux for up to 30 days first. The numbers are [Roblox's](https://create.roblox.com/docs/marketplace/marketplace-fees-and-commissions) from January 2027 and may change. Don't expect a share for what you buy yourself.

## Files

- `server.luau` reads what the player came for and opens Roblox's purchase window, one for everything.
- `wares.luau` reads and writes the short list of items that DXMproject hands to the game.
- `client.luau` draws the shop: search, prices and buttons.
- `make_place.py` puts them into a place file.

---

## เปิดเกมร้านค้า

เกมนี้อยู่เบื้องหลังปุ่ม **Buy** ในหน้า Shop ของ DXMproject เพราะ Roblox แบ่งเงินจากไอเทมที่ขายในเกมให้เจ้าของเกม คนซื้อจ่ายราคาเดิม และ Roblox ถามยืนยันก่อนจ่ายทุกครั้ง

ส่วนแบ่งเข้าบัญชีที่เป็นเจ้าของเกม จึงต้องล็อกอินเป็น **@aniro_qp**

1. เปิดไฟล์ `DXMproject Shop.rbxlx` ใน Roblox Studio (ถ้าไม่มีไฟล์ ให้รันคำสั่งในข้อ 1 ด้านบน)
2. เลือก **File → Publish to Roblox** ตั้งชื่อให้ขึ้นต้นด้วย `DXMproject Shop` เพราะโปรแกรมหาเกมจากชื่อนี้
3. ไปที่ **File → Experience Settings → Security** แล้วเปิด **Allow Third Party Sales** ถ้าไม่เปิด Roblox จะไม่ยอมขายของที่คนอื่นทำ
4. ตอบแบบสอบถามเนื้อหาใน [Creator Hub](https://create.roblox.com/dashboard/creations) แล้วตั้งเกมเป็นสาธารณะ บัญชีต้องมีอายุอย่างน้อยสองวันและผ่านการยืนยันอายุ ถ้าอยากให้คนอายุต่ำกว่า 16 เข้าได้ มี[เงื่อนไขเพิ่ม](https://create.roblox.com/docs/production/publishing/publish-experiences-and-places)

ถ้าเกมออนไลน์อยู่แล้ว ให้เปิดไฟล์ใหม่ เลือก **File → Publish to Roblox As** แล้วเลือกเกมเดิม เพราะตัวเก่าขายได้ทีละชิ้นเท่านั้น

เท่านี้ก็เสร็จ DXMproject ทุกเครื่องจะหาเกมเจอเองแล้วแสดงปุ่ม **Buy**

ส่วนแบ่งคือ 40% สำหรับไอเทม 3D และ 10% สำหรับเสื้อ กางเกง และ T-shirt แบบคลาสสิก Roblox พักเงินไว้ไม่เกิน 30 วันก่อนจ่าย และไม่ควรหวังส่วนแบ่งจากของที่ซื้อเอง
