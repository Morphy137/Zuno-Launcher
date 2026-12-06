<Frame name="H · Hidden state (subtle)" x={1280} y={10750} flex="row" w={1200} h={420} gap={21}>
  <Frame name="H1 · Micro notch" w={386} h={420} bg="#D9E4F5" overflow="hidden">
    <Ellipse name="Ellipse" x={20} y={60} w={340} h={320} bg="#7FB0EE" blur={110} />
    <Vector name="Vector" x={165} w={56} h={8} bg="#F3F3F3CC" shadow="0 1 3 #0000001A" paths={[
      {
        windingRule: "NONZERO",
        data: "M0 0C2.209138999323174 0 4 1.7908610006768266 4 4L4 5C4 6.656854249492381 5.34314575050762 8 7 8L49 8C50.65685424949238 8 52 6.65685424949238 52 5L52 4C52 1.790861000676827 53.79086100067683 4.440892098500626e-16 56 0L0 0Z"
      }
    ]} />
    <Frame name="Frame" x={73} y={110} w={240} h={64} bg="#D9E4F5" stroke="#0000001A" rounded={8} overflow="hidden">
      <Vector name="Vector" x={8} w={224} h={32} bg="#F3F3F3CC" shadow="0 2 6 #0000001A" paths={[
        {
          windingRule: "NONZERO",
          data: "M0 0C8.836555997292695 0 16 7.1634440027073065 16 16L16 20C16 26.627416997969522 21.37258300203048 32 28 32L196 32C202.62741699796953 32 208 26.62741699796952 208 20L208 16C208 7.163444002707308 215.1634440027073 1.7763568394002505e-15 224 0L0 0Z"
        }
      ]} />
      <Text name="Text" x={206} y={44} color="#5F5F5F" size={11} font="Segoe UI">4×</Text>
    </Frame>
    <Frame name="Frame" x={16} y={290} flex="col" w={354} gap={4} p={14} bg="#FFFFFFE6" stroke="#0000000F" rounded={8}>
      <Frame name="Frame" flex="row" gap={8} items="center">
        <Text name="Text" color="#1A1A1A" size={15} font="Segoe UI" weight={600}>H1 · Micro notch</Text>
        <Frame name="Frame" flex="col" py={2} px={6} bg="#0067C0" rounded={4}>
          <Text name="Text" color="#FFFFFF" size={10} font="Segoe UI" weight={600}>Default</Text>
        </Frame>
      </Frame>
      <Text name="Text" w="fill" color="#5F5F5F" size={12} font="Segoe UI">56 × 8 px sliver in the dock material. Same fused shape as the dock, so it reads as part of the edge.</Text>
    </Frame>
  </Frame>
  <Frame name="H2 · Hairline" w={386} h={420} bg="#D9E4F5" overflow="hidden">
    <Ellipse name="Ellipse" x={20} y={60} w={340} h={320} bg="#7FB0EE" blur={110} />
    <Frame name="Frame" x={171} y={3} w={44} h={3} bg="#1A1A1A40" rounded={2} />
    <Frame name="Frame" x={73} y={110} w={240} h={64} bg="#D9E4F5" stroke="#0000001A" rounded={8} overflow="hidden">
      <Frame name="Frame" x={32} y={12} w={176} h={12} bg="#1A1A1A40" rounded={6} />
      <Text name="Text" x={206} y={44} color="#5F5F5F" size={11} font="Segoe UI">4×</Text>
    </Frame>
    <Frame name="Frame" x={16} y={290} flex="col" w={354} gap={4} p={14} bg="#FFFFFFE6" stroke="#0000000F" rounded={8}>
      <Text name="Text" color="#1A1A1A" size={15} font="Segoe UI" weight={600}>H2 · Hairline</Text>
      <Text name="Text" w="fill" color="#5F5F5F" size={12} font="Segoe UI">44 × 3 px line at 25 % ink, like a phone home indicator. Even quieter on busy wallpapers.</Text>
    </Frame>
  </Frame>
  <Frame name="H3 · Invisible" w={386} h={420} bg="#D9E4F5" overflow="hidden">
    <Ellipse name="Ellipse" x={20} y={60} w={340} h={320} bg="#7FB0EE" blur={110} />
    <Frame name="Frame" x={43} w={300} h={6} bg="#0067C014" stroke="#0067C066" />
    <Frame name="Frame" x={118} y={14} flex="col" py={3} px={8} bg="#FFFFFFE6" stroke="#0000000F" rounded={4}>
      <Text name="Text" color="#0067C0" size={11} font="Segoe UI">Hot zone · not rendered</Text>
    </Frame>
    <Frame name="Frame" x={16} y={290} flex="col" w={354} gap={4} p={14} bg="#FFFFFFE6" stroke="#0000000F" rounded={8}>
      <Text name="Text" color="#1A1A1A" size={15} font="Segoe UI" weight={600}>H3 · Invisible</Text>
      <Text name="Text" w="fill" color="#5F5F5F" size={12} font="Segoe UI">Nothing drawn. Pushing the cursor into the edge (or the hotkey) reveals the dock. Cleanest, least discoverable.</Text>
    </Frame>
  </Frame>
</Frame>