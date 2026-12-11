"""Example functions for rules/examples/shop.json: the program's own side.

    python3.14 -B -I bindings/python/chat.py --rules rules/examples/shop.json \
        --actions rules/examples/shop_actions.py

Tim's core only says which function to call with which values; these run
here, in your program. Each takes the action's slots as keyword arguments and
returns the text for {result}; raising an exception counts as failed. The data
below is made up for the example.
"""

ORDERS = {"1234": "กำลังจัดส่ง ถึงพรุ่งนี้", "5678": "ส่งถึงแล้ว"}
PRODUCTS = ("เสื้อยืดสีขาว", "กางเกงยีนส์", "หมวกแก๊ป")


def check_order(order_no):
    if order_no not in ORDERS:
        raise LookupError("ไม่พบออเดอร์นี้")
    return ORDERS[order_no]


def find_product(product):
    found = [p for p in PRODUCTS if product in p]
    return f"มี {', '.join(found)} ครับ" if found else f"ยังไม่มี {product} ครับ"


def cancel_order(order_no):
    if order_no not in ORDERS:
        raise LookupError("ไม่พบออเดอร์นี้")
    return "ok"
