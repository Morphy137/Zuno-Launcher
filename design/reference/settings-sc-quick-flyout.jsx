<Frame name="SC · Quick settings popover" y={1660} w={1200} h={750} bg="#D9E4F5" overflow="hidden">
  <Ellipse name="Ellipse" x={240} y={160} w={720} h={560} bg="#7FB0EE" effects={[foregroundBlur(150)]} />
  <Frame name="Frame" x={20} y={20} flex="col" w={300} gap={4} p={14} bg="#FFFFFFE6" stroke="#0000000F" rounded={8}>
    <Text name="Text" color="#1A1A1A" size={15} font="Segoe UI" weight={600} fontFeatures={{ liga: true, calt: true }}>SC · Quick settings popover</Text>
    <Text name="Text" w="fill" color="#5F5F5F" size={12} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>The gear opens a small flyout with the most used toggles; "All settings" opens SA. Pairs with SA1–SA3.</Text>
  </Frame>
  <Frame name="Window" x={170} y={186} flex="row" w={860} h={440} bg="#F3F3F3F2" stroke="#0000001A" rounded={8} overflow="hidden" effects={[
    dropShadow({
      x: 0,
      y: 32,
      radius: 64,
      color: "#00000038",
      showShadowBehindNode: true
    })
  ]}>
    <Frame name="Frame" flex="col" h="fill" w={580} gap={12} pt={24} pr={24} pb={16} pl={24}>
      <Frame name="Frame" flex="row" w="fill" gap={8} items="center">
        <Frame name="Frame" flex="row" w={448} h={34} grow={1} gap={10} items="center" py={0} px={12} bg="#FFFFFF" stroke="#0000001A" rounded={4}>
          <Icon name="fluent:search-20-regular" size={16} color="#5F5F5F" />
          <Text name="Text" color="#8A8A8A" size={13} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Search apps, sets and scripts</Text>
        </Frame>
        <Frame name="Frame" flex="row" w={34} h={34} justify="center" items="center" bg="#FFFFFFB3" stroke="#0000000F" rounded={4}>
          <Icon name="fluent:panel-right-20-regular" size={16} color="#0067C0" />
        </Frame>
        <Frame name="Frame" flex="row" w={34} h={34} justify="center" items="center" rounded={4}>
          <Icon name="fluent:more-horizontal-20-regular" size={16} color="#1A1A1A" />
        </Frame>
      </Frame>
      <Frame name="Frame" flex="row" w="fill" items="center" py={0} px={4}>
        <Frame name="Frame" flex="row" w={474} grow={1} gap={6} items="center">
          <Icon name="fluent:chevron-down-16-regular" size={12} color="#5F5F5F" />
          <Text name="Text" color="#1A1A1A" font="Segoe UI" weight={600} fontFeatures={{ liga: true, calt: true }}>Pinned</Text>
        </Frame>
        <Text name="Text" color="#5F5F5F" size={12} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>All apps ›</Text>
      </Frame>
      <Frame name="Frame" flex="col" w="fill" gap={4}>
        <Frame name="Frame" flex="row" gap={4}>
          <Frame name="Frame" flex="col" h={84} w={126} gap={6} justify="center" items="center" bg="#FFFFFFB3" rounded={4}>
            <Frame name="Frame" flex="row" w={42} h={42} gap={3} wrap p={6} bg="#FFFFFF" stroke="#0000000F" rounded={6}>
              <Icon name="logos:visual-studio-code" size={13} />
              <Icon name="simple-icons:github" size={13} color="#1A1A1A" />
              <Icon name="logos:docker-icon" size={13} />
              <Icon name="logos:postman-icon" size={13} />
            </Frame>
            <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Dev</Text>
          </Frame>
          <Frame name="Frame" flex="col" h={84} w={126} gap={6} justify="center" items="center" rounded={4}>
            <Frame name="Frame" flex="row" w={42} h={42} gap={3} wrap p={6} bg="#FFFFFFB3" stroke="#0000000F" rounded={6}>
              <Icon name="logos:figma" size={13} />
              <Icon name="logos:adobe-photoshop" size={13} />
              <Icon name="logos:blender" size={13} />
              <Icon name="logos:notion-icon" size={13} />
            </Frame>
            <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Design</Text>
          </Frame>
          <Frame name="Frame" flex="col" h={84} w={126} gap={6} justify="center" items="center" rounded={4}>
            <Frame name="Frame" flex="row" w={42} h={42} gap={3} wrap p={6} bg="#FFFFFFB3" stroke="#0000000F" rounded={6}>
              <Icon name="simple-icons:steam" size={13} color="#1B2838" />
              <Icon name="simple-icons:epicgames" size={13} color="#1A1A1A" />
              <Icon name="simple-icons:modrinth" size={13} color="#1BD96A" />
              <Icon name="logos:discord-icon" size={13} />
            </Frame>
            <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Gaming</Text>
          </Frame>
          <Frame name="Frame" flex="col" h={84} w={126} gap={6} justify="center" items="center" rounded={4}>
            <Frame name="Frame" flex="row" w={42} h={42} gap={3} wrap p={6} bg="#FFFFFFB3" stroke="#0000000F" rounded={6}>
              <Icon name="simple-icons:claude" size={13} color="#D97757" />
              <Icon name="logos:openai-icon" size={13} />
              <Icon name="simple-icons:googlegemini" size={13} color="#8E75FF" />
              <Icon name="logos:jetbrains-icon" size={13} />
            </Frame>
            <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>AI Agents</Text>
          </Frame>
        </Frame>
        <Frame name="Frame" flex="row" gap={4}>
          <Frame name="Frame" flex="col" h={84} w={126} gap={6} justify="center" items="center" rounded={4}>
            <Icon name="logos:chrome" size={32} />
            <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Chrome</Text>
          </Frame>
          <Frame name="Frame" flex="col" h={84} w={126} gap={6} justify="center" items="center" rounded={4}>
            <Icon name="logos:spotify-icon" size={32} />
            <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Spotify</Text>
          </Frame>
          <Frame name="Frame" flex="col" h={84} w={126} gap={6} justify="center" items="center" rounded={4}>
            <Icon name="logos:obsidian-icon" size={32} />
            <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Obsidian</Text>
          </Frame>
          <Frame name="Frame" flex="col" h={84} w={126} gap={6} justify="center" items="center" rounded={4}>
            <Icon name="vscode-icons:file-type-powershell" size={32} />
            <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>dev-up.ps1</Text>
          </Frame>
        </Frame>
      </Frame>
      <Frame name="Frame" flex="row" w="fill" items="center" py={0} px={4}>
        <Frame name="Frame" flex="row" w={524} grow={1} gap={6} items="center">
          <Icon name="fluent:chevron-right-16-regular" size={12} color="#5F5F5F" />
          <Text name="Text" color="#1A1A1A" font="Segoe UI" weight={600} fontFeatures={{ liga: true, calt: true }}>Recent</Text>
          <Text name="Text" color="#8A8A8A" size={12} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>· 3 items</Text>
        </Frame>
      </Frame>
      <Frame name="Frame" w="fill" h={53} grow={1} />
      <Frame name="Frame" w="fill" h={1} bg="#0000000F" />
      <Frame name="Frame" flex="row" w="fill" items="center">
        <Frame name="Frame" flex="row" w={502} grow={1} gap={6} items="center">
          <Frame name="Frame" flex="row" h={30} gap={6} items="center" py={0} px={8} rounded={4}>
            <Icon name="fluent:edit-20-regular" size={14} color="#1A1A1A" />
            <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Edit sections</Text>
          </Frame>
        </Frame>
        <Frame name="Frame" flex="row" w={30} h={30} justify="center" items="center" rounded={4}>
          <Icon name="fluent:settings-20-regular" size={16} color="#1A1A1A" />
        </Frame>
      </Frame>
    </Frame>
    <Frame name="Frame" w={1} h="fill" bg="#0000000F" />
    <Frame name="Frame" flex="col" h="fill" w={279} gap={10} p={18} bg="#EBEBEB80">
      <Frame name="Frame" flex="row" w="fill" gap={10} items="center">
        <Text name="Text" grow={1} color="#1A1A1A" font="Segoe UI" weight={600} fontFeatures={{ liga: true, calt: true }}>Widgets</Text>
        <Icon name="fluent:add-16-regular" size={16} color="#1A1A1A" />
        <Icon name="fluent:chevron-right-16-regular" size={14} color="#5F5F5F" />
      </Frame>
      <Frame name="Frame" flex="col" w="fill" gap={8} p={12} bg="#FFFFFF" stroke="#0000000F" rounded={8}>
        <Frame name="Frame" flex="row" w="fill" gap={8} items="center">
          <Icon name="simple-icons:claude" size={16} color="#D97757" />
          <Text name="Text" grow={1} color="#1A1A1A" size={12} font="Segoe UI" weight={600} fontFeatures={{ liga: true, calt: true }}>Claude · weekly usage</Text>
          <Text name="Text" color="#5F5F5F" size={12} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>62%</Text>
        </Frame>
        <Frame name="Frame" flex="row" w="fill" h={4} bg="#0000000F" rounded={2}>
          <Frame name="Frame" w={150} h={4} bg="#0067C0" rounded={2} />
        </Frame>
        <Text name="Text" color="#8A8A8A" size={11} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Resets in 3 days</Text>
      </Frame>
      <Frame name="Frame" flex="col" w="fill" gap={8} p={12} bg="#FFFFFF" stroke="#0000000F" rounded={8}>
        <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI" weight={600} fontFeatures={{ liga: true, calt: true }}>Subscriptions</Text>
        <Frame name="Frame" flex="row" w="fill" gap={8} items="center">
          <Icon name="logos:spotify-icon" size={16} />
          <Text name="Text" grow={1} color="#1A1A1A" size={12} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Spotify</Text>
          <Text name="Text" color="#5F5F5F" size={11} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>in 3 days</Text>
        </Frame>
        <Frame name="Frame" flex="row" w="fill" gap={8} items="center">
          <Icon name="simple-icons:openai" size={15} color="#1A1A1A" />
          <Text name="Text" grow={1} color="#1A1A1A" size={12} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>ChatGPT Plus</Text>
          <Text name="Text" color="#5F5F5F" size={11} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>in 12 days</Text>
        </Frame>
      </Frame>
      <Frame name="Frame" flex="col" w="fill" gap={6} p={12} bg="#FFFFFF" stroke="#0000000F" rounded={8}>
        <Frame name="Frame" flex="row" w="fill" gap={8} items="center">
          <Frame name="Frame" w={8} h={8} bg="#0F7B0F" rounded={4} />
          <Text name="Text" grow={1} color="#1A1A1A" size={12} font="Segoe UI" weight={600} fontFeatures={{ liga: true, calt: true }}>Dev set running</Text>
        </Frame>
        <Text name="Text" color="#5F5F5F" size={11} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>5 of 7 apps open · 2 monitors</Text>
      </Frame>
    </Frame>
  </Frame>
  <Frame name="Taskbar" y={702} flex="row" w={1200} h={48} gap={16} justify="center" items="center" bg="#F3F3F3" stroke="#0000000F">
    <Icon name="logos:microsoft-windows-icon" size={22} />
    <Icon name="fluent-emoji-flat:file-folder" size={24} />
    <Icon name="logos:microsoft-edge" size={22} />
  </Frame>
  <Frame name="Dock" x={366} y={638} w={468} h={65} visible={false}>
    <Vector name="Vector" w={468} h={65} bg="#F3F3F3" effects={[
      dropShadow({
        x: 0,
        y: -4,
        radius: 18,
        color: "#0000001A",
        showShadowBehindNode: true
      })
    ]} paths={[
      {
        windingRule: "NONZERO",
        data: "M0 65C13.254834175109863 65 24 54.25483417510986 24 41L24 12C24 5.372582912445068 29.37258291244507 1.7763568394002505e-15 36 0L432 0C438.62741708755493 0 444 5.372582912445068 444 12L444 41C444 54.25483417510986 454.74516582489014 65 468 65L0 65Z"
      }
    ]} />
    <Frame name="Frame" x={24} flex="row" w={420} h={64} gap={4} items="center" py={0} px={10}>
      <Frame name="Frame" flex="row" w={40} h={40} justify="center" items="center" bg="#0067C0" rounded={4}>
        <Icon name="fluent:grid-20-filled" size={18} color="#FFFFFF" />
      </Frame>
      <Frame name="Frame" w={1} h={26} bg="#0000001A" />
      <Frame name="Frame" flex="row" h={32} gap={6} items="center" py={0} px={8} bg="#FFFFFFB3" stroke="#0000000F" rounded={4}>
        <Frame name="Frame" w={3} h={14} bg="#0067C0" rounded={2} />
        <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI" weight={600} fontFeatures={{ liga: true, calt: true }}>Dev</Text>
        <Icon name="fluent:chevron-up-down-16-regular" size={12} color="#5F5F5F" />
      </Frame>
      <Frame name="Frame" flex="col" h={46} w={40} gap={4} justify="center" items="center">
        <Icon name="logos:visual-studio-code" size={26} />
        <Frame name="Frame" w={6} h={3} bg="#8A8A8A" rounded={2} />
      </Frame>
      <Frame name="Frame" flex="col" h={46} w={40} gap={4} justify="center" items="center">
        <Icon name="logos:chrome" size={26} />
        <Frame name="Frame" w={6} h={3} bg="#8A8A8A" rounded={2} />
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
  <Frame name="Quick settings" x={425} y={395} flex="col" w={300} gap={2} p={6} bg="#F9F9F9" stroke="#0000000F" rounded={8} effects={[
    dropShadow({
      x: 0,
      y: 8,
      radius: 16,
      color: "#00000024",
      showShadowBehindNode: true
    })
  ]}>
    <Frame name="Frame" flex="row" w="fill" h={40} gap={12} items="center" py={0} px={10} rounded={4}>
      <Icon name="fluent:power-20-regular" size={16} color="#1A1A1A" />
      <Text name="Text" grow={1} color="#1A1A1A" size={13} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Start with Windows</Text>
      <Frame name="Frame" w={40} h={20} bg="#0067C0" rounded={10}>
        <Ellipse name="Ellipse" x={24} y={4} w={12} h={12} bg="#FFFFFF" />
      </Frame>
    </Frame>
    <Frame name="Frame" flex="row" w="fill" h={40} gap={12} items="center" py={0} px={10} rounded={4}>
      <Icon name="fluent:eye-off-20-regular" size={16} color="#1A1A1A" />
      <Text name="Text" grow={1} color="#1A1A1A" size={13} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Auto-hide dock</Text>
      <Frame name="Frame" w={40} h={20} bg="#0067C0" rounded={10}>
        <Ellipse name="Ellipse" x={24} y={4} w={12} h={12} bg="#FFFFFF" />
      </Frame>
    </Frame>
    <Frame name="Frame" flex="row" w="fill" h={40} gap={12} items="center" py={0} px={10} bg="#0000000A" rounded={4}>
      <Icon name="fluent:local-language-20-regular" size={16} color="#1A1A1A" />
      <Text name="Text" grow={1} color="#1A1A1A" size={13} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Language</Text>
      <Text name="Text" color="#5F5F5F" size={12} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Windows default</Text>
      <Icon name="fluent:chevron-right-16-regular" size={12} color="#5F5F5F" />
    </Frame>
    <Frame name="Frame" w="fill" h={1} bg="#0000000F" />
    <Frame name="Frame" flex="row" w="fill" h={40} gap={12} items="center" py={0} px={10} rounded={4}>
      <Icon name="fluent:settings-20-regular" size={16} color="#1A1A1A" />
      <Text name="Text" grow={1} color="#1A1A1A" size={13} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>All settings</Text>
      <Icon name="fluent:chevron-right-16-regular" size={12} color="#5F5F5F" />
    </Frame>
  </Frame>
</Frame>