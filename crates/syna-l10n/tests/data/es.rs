&[
    ("-app", "-app = Syna\n"),
    ("inbox", "inbox =\n    { $count ->\n        [one] Un mensaje\n       *[other] { $count } mensajes\n    }\n    .tooltip = { -app }\n"),
]
