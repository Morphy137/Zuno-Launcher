<Frame name="R · Reveal sequence" y={11250} flex="row" w={1200} h={300} gap={20}>
  <Frame name="R1 · Hidden" w={280} h={300} bg="#D9E4F5" overflow="hidden">
    <Ellipse name="Ellipse" y={60} w={280} h={260} bg="#7FB0EE" blur={100} />
    <Vector name="Vector" x={112} w={56} h={8} bg="#F3F3F3CC" shadow="0 1 3 #0000001A" paths={[
      {
        windingRule: "NONZERO",
        data: "M0 0C2.209138999323174 0 4 1.7908610006768266 4 4L4 5C4 6.656854249492381 5.34314575050762 8 7 8L49 8C50.65685424949238 8 52 6.65685424949238 52 5L52 4C52 1.790861000676827 53.79086100067683 4.440892098500626e-16 56 0L0 0Z"
      }
    ]} />
    <Frame name="Frame" x={16} y={214} flex="col" w={248} gap={4} p={12} bg="#FFFFFFE6" stroke="#0000000F" rounded={8}>
      <Text name="Text" color="#1A1A1A" font="Segoe UI" weight={600}>1 · Hidden</Text>
      <Text name="Text" w="fill" color="#5F5F5F" size={12} font="Segoe UI">Micro notch only. Fades to 40 % after 3 s idle.</Text>
    </Frame>
  </Frame>
  <Frame name="R2 · Peek" w={360} h={300} bg="#D9E4F5" overflow="hidden">
    <Ellipse name="Ellipse" x={20} y={60} w={320} h={260} bg="#7FB0EE" blur={100} />
    <Frame name="Peek" x={66} w={228} h={36}>
      <Vector name="Vector" w={228} h={36} bg="#F3F3F3" shadow="0 4 12 #00000024" paths={[
        {
          windingRule: "NONZERO",
          data: "M0 0C13.254833995939043 0 24 10.745166004060959 24 24L24 24C24 30.627416997969522 29.37258300203048 36 36 36L192 36C198.62741699796953 36 204 30.62741699796952 204 24L204 24C204 10.745166004060962 214.74516600406096 3.552713678800501e-15 228 0L0 0Z"
        }
      ]} />
      <Frame name="Frame" x={24} flex="row" w={180} h={34} gap={6} justify="center" items="center">
        <Frame name="Frame" w={6} h={6} bg="#0F7B0F" rounded={3} />
        <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI" weight={600}>Dev</Text>
        <Text name="Text" color="#5F5F5F" size={12} font="Segoe UI">· 3 running</Text>
        <Icon name="logos:visual-studio-code" size={14} />
        <Icon name="logos:chrome" size={14} />
        <Icon name="logos:docker-icon" size={14} />
      </Frame>
    </Frame>
    <Icon name="lucide:mouse-pointer-2" size={18} color="#1A1A1A" />
    <Frame name="Frame" x={16} y={214} flex="col" w={328} gap={4} p={12} bg="#FFFFFFE6" stroke="#0000000F" rounded={8}>
      <Text name="Text" color="#1A1A1A" font="Segoe UI" weight={600}>2 · Peek (cursor reaches the edge)</Text>
      <Text name="Text" w="fill" color="#5F5F5F" size={12} font="Segoe UI">Grows into a small notch with the active section and running apps.</Text>
    </Frame>
  </Frame>
  <Frame name="R3 · Expanded" w={520} h={300} bg="#D9E4F5" overflow="hidden">
    <Ellipse name="Ellipse" x={40} y={60} w={440} h={260} bg="#7FB0EE" blur={100} />
    <Frame name="Dock" x={26} w={468} h={64}>
      <Vector name="Vector" w={468} h={64} bg="#F3F3F3" shadow="0 8 24 #00000029" paths={[
        {
          windingRule: "NONZERO",
          data: "M0 0C13.254833995939043 0 24 10.745166004060959 24 24L24 52C24 58.62741699796952 29.37258300203048 64 36 64L432 64C438.62741699796953 64 444 58.62741699796952 444 52L444 24C444 10.745166004060962 454.74516600406093 3.552713678800501e-15 468 0L0 0Z"
        }
      ]} />
      <Frame name="Frame" x={24} flex="row" w={420} h={64} gap={4} items="center" py={0} px={10}>
        <Frame name="Frame" flex="row" w={40} h={40} justify="center" items="center" bg="#0067C0" rounded={4}>
          <Icon name="fluent:grid-20-filled" size={18} color="#FFFFFF" />
        </Frame>
        <Frame name="Frame" w={1} h={26} bg="#0000001A" />
        <Frame name="Frame" flex="row" h={32} gap={6} items="center" py={0} px={8} bg="#FFFFFFB3" stroke="#0000000F" rounded={4}>
          <Frame name="Frame" w={3} h={14} bg="#0067C0" rounded={2} />
          <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI" weight={600}>Dev</Text>
          <Icon name="fluent:chevron-up-down-16-regular" size={12} color="#5F5F5F" />
        </Frame>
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
        <Frame name="Frame" flex="col" h={46} w={40} gap={4} justify="center" items="center">
          <Icon name="logos:postman-icon" size={26} />
          <Frame name="Frame" w={6} h={3} bg="#8A8A8A00" rounded={2} />
        </Frame>
        <Frame name="Frame" w={1} h={26} bg="#0000001A" />
        <Frame name="Frame" flex="row" w={36} h={36} justify="center" items="center" rounded={4}>
          <Icon name="fluent:play-20-regular" size={18} color="#1A1A1A" />
        </Frame>
      </Frame>
    </Frame>
    <Frame name="Frame" x={16} y={214} flex="col" w={488} gap={4} p={12} bg="#FFFFFFE6" stroke="#0000000F" rounded={8}>
      <Text name="Text" color="#1A1A1A" font="Segoe UI" weight={600}>3 · Expanded (dwell 300 ms, click or hotkey)</Text>
      <Text name="Text" w="fill" color="#5F5F5F" size={12} font="Segoe UI">Full dock. Collapses back to the micro notch when the cursor leaves.</Text>
    </Frame>
  </Frame>
</Frame>