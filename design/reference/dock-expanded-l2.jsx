<Frame name="L2 · Mark + section dots" x={1280} y={340} w={1200} h={220} bg="#D9E4F5" overflow="hidden">
  <Ellipse name="Ellipse" x={240} y={20} w={720} h={360} bg="#7FB0EE" blur={150} />
  <Frame name="Dock" x={284} w={632} h={64}>
    <Vector name="Shape" w={632} h={64} bg="#F3F3F3" shadow="0 8 24 #00000029" paths={[
      {
        windingRule: "NONZERO",
        data: "M0 0C13.254833995939043 0 24 10.745166004060959 24 24L24 52C24 58.62741699796952 29.37258300203048 64 36 64L596 64C602.6274169979695 64 608 58.62741699796952 608 52L608 24C608 10.745166004060962 618.7451660040609 3.552713678800501e-15 632 0L0 0Z"
      }
    ]} />
    <Frame name="Content" x={24} flex="row" h={64} gap={4} items="center" py={0} px={12}>
      <Frame name="Left" flex="row" h={40} gap={6} items="center" pr={2}>
        <Frame name="Mark" flex="row" w={32} h={32} justify="center" items="center" fills={[
          linearGradient([["#3AA0FF", 0], ["#0058B0", 1]], { transform: [[0, 1, 0], [-1, 0, 1]] })
        ]} rounded={8}>
          <Vector name="Vector" w={14} h={14} stroke="#FFFFFF" strokeWidth={2.4} strokeCap="round" strokeJoin="round" paths={[{ windingRule: "NONE", data: "M1 1L13 1L1 13L13 13" }]} />
        </Frame>
        <Frame name="Section dots" flex="col" gap={3} items="center">
          <Frame name="Frame" w={4} h={10} bg="#0067C0" rounded={2} />
          <Frame name="Frame" w={4} h={4} bg="#0000003D" rounded={2} />
          <Frame name="Frame" w={4} h={4} bg="#0000003D" rounded={2} />
        </Frame>
      </Frame>
      <Frame name="Frame" w={1} h={26} bg="#0000001A" />
      <Frame name="Frame" flex="col" h={46} w={40} gap={4} justify="center" items="center">
        <Icon name="logos:visual-studio-code" size={26} />
        <Frame name="Frame" w={6} h={3} bg="#8A8A8A" rounded={2} />
      </Frame>
      <Frame name="Frame" flex="col" h={46} w={40} gap={4} justify="center" items="center" bg="#FFFFFFB3" rounded={4}>
        <Icon name="logos:chrome" size={26} />
        <Frame name="Frame" w={14} h={3} bg="#0067C0" rounded={2} />
      </Frame>
      <Frame name="Frame" flex="col" h={46} w={40} gap={4} justify="center" items="center">
        <Icon name="simple-icons:github" size={24} color="#1A1A1A" />
        <Frame name="Frame" w={6} h={3} bg="#8A8A8A00" rounded={2} />
      </Frame>
      <Frame name="Frame" flex="col" h={46} w={40} gap={4} justify="center" items="center">
        <Icon name="logos:docker-icon" size={26} />
        <Frame name="Frame" w={6} h={3} bg="#8A8A8A" rounded={2} />
      </Frame>
      <Frame name="Frame" w={1} h={26} bg="#0000001A" />
      <Frame name="Frame" flex="row" h={40} gap={8} items="center" py={0} px={10} bg="#FFFFFFB3" stroke="#0000000F" rounded={4}>
        <Icon name="simple-icons:claude" size={16} color="#D97757" />
        <Frame name="Frame" flex="col" gap={4}>
          <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI" weight={600}>62%</Text>
          <Frame name="Frame" w={40} h={3} bg="#0000000F" rounded={2}>
            <Frame name="Frame" w={25} h={3} bg="#0067C0" rounded={2} />
          </Frame>
        </Frame>
      </Frame>
      <Frame name="Frame" flex="row" h={40} gap={8} items="center" py={0} px={10} bg="#FFFFFFB3" stroke="#0000000F" rounded={4}>
        <Icon name="logos:spotify-icon" size={18} />
        <Frame name="Frame" flex="col">
          <Text name="Text" color="#1A1A1A" size={11} font="Segoe UI" weight={600}>Lo-fi beats</Text>
          <Text name="Text" color="#5F5F5F" size={10} font="Segoe UI">Chillhop</Text>
        </Frame>
        <Icon name="fluent:previous-20-filled" size={12} color="#1A1A1A" />
        <Icon name="fluent:pause-20-filled" size={14} color="#1A1A1A" />
        <Icon name="fluent:next-20-filled" size={12} color="#1A1A1A" />
      </Frame>
      <Frame name="Frame" w={1} h={26} bg="#0000001A" />
      <Frame name="Frame" flex="row" w={32} h={32} justify="center" items="center" rounded={4}>
        <Icon name="fluent:mail-20-regular" size={16} color="#1A1A1A" />
      </Frame>
      <Frame name="Frame" flex="row" w={32} h={32} justify="center" items="center" rounded={4}>
        <Icon name="fluent:play-20-regular" size={16} color="#1A1A1A" />
      </Frame>
    </Frame>
  </Frame>
  <Frame name="Note" x={20} y={116} flex="col" w={560} gap={4} p={14} bg="#FFFFFFE6" stroke="#0000000F" rounded={8}>
    <Text name="Text" color="#1A1A1A" size={15} font="Segoe UI" weight={600}>L2 · Mark + section dots</Text>
    <Text name="Text" w="fill" color="#5F5F5F" size={12} font="Segoe UI">~44 px. The mark opens Zuno; the dots show the active section (1 of 3). Scroll or click a dot to switch; the name shows in a tooltip.</Text>
  </Frame>
  <Frame name="Tooltip" x={330} y={72} flex="row" h={26} gap={6} items="center" py={0} px={8} bg="#F9F9F9" stroke="#0000000F" rounded={4} shadow="0 2 6 #0000001F">
    <Text name="Text" color="#1A1A1A" size={11} font="Segoe UI" weight={600}>Dev</Text>
    <Text name="Text" color="#8A8A8A" size={11} font="Segoe UI">1 of 3 · scroll to switch</Text>
  </Frame>
</Frame>