-app = Syna
inbox = { $count ->
    [one] Un mensaje
   *[other] { $count } mensajes
}
    .tooltip = { -app }
