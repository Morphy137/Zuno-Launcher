<Frame name="V2 · Set opened (overlay)" x={1280} w={1200} h={750} bg="#D9E4F5" overflow="hidden">
  <Ellipse name="Ellipse" x={240} y={160} w={720} h={560} bg="#7FB0EE" blur={150} />
  <Frame name="Frame" x={20} y={20} flex="col" w={300} gap={4} p={14} bg="#FFFFFFE6" stroke="#0000000F" rounded={8}>
    <Text name="Text" color="#1A1A1A" size={15} font="Segoe UI" weight={600}>V2 · Set opened (Windows 11 style)</Text>
    <Text name="Text" w="fill" color="#5F5F5F" size={12} font="Segoe UI">Clicking a set opens it on top of the window, like a Start folder. Rename inline, launch the whole set or edit its layout. Click outside or Esc to close.</Text>
  </Frame>
  <Frame name="Window" x={170} y={186} flex="row" w={860} h={440} bg="#F3F3F3F2" stroke="#0000001A" rounded={8} overflow="hidden" shadow="0 32 64 #00000038">
    <Frame name="Frame" flex="col" w={580} h="fill" gap={12} pt={24} pr={24} pb={16} pl={24}>
      <Frame name="Frame" flex="row" w="fill" gap={8} items="center">
        <Frame name="Frame" flex="row" h={34} grow={1} gap={10} items="center" py={0} px={12} bg="#FFFFFF" stroke="#0000001A" rounded={4}>
          <Icon name="fluent:search-20-regular" size={16} color="#5F5F5F" />
          <Text name="Text" color="#8A8A8A" size={13} font="Segoe UI">Search apps, sets and scripts</Text>
        </Frame>
        <Frame name="Frame" flex="row" w={34} h={34} justify="center" items="center" bg="#FFFFFFB3" stroke="#0000000F" rounded={4}>
          <Icon name="fluent:panel-right-20-regular" size={16} color="#0067C0" />
        </Frame>
        <Frame name="Frame" flex="row" w={34} h={34} justify="center" items="center" rounded={4}>
          <Icon name="fluent:more-horizontal-20-regular" size={16} color="#1A1A1A" />
        </Frame>
      </Frame>
      <Frame name="Frame" flex="row" w="fill" items="center" py={0} px={4}>
        <Frame name="Frame" flex="row" grow={1} gap={6} items="center">
          <Icon name="fluent:chevron-down-16-regular" size={12} color="#5F5F5F" />
          <Text name="Text" color="#1A1A1A" font="Segoe UI" weight={600}>Pinned</Text>
        </Frame>
        <Text name="Text" color="#5F5F5F" size={12} font="Segoe UI">All apps ›</Text>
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
            <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI">Dev</Text>
          </Frame>
          <Frame name="Frame" flex="col" h={84} w={126} gap={6} justify="center" items="center" rounded={4}>
            <Frame name="Frame" flex="row" w={42} h={42} gap={3} wrap p={6} bg="#FFFFFFB3" stroke="#0000000F" rounded={6}>
              <Icon name="logos:figma" size={13} />
              <Icon name="logos:adobe-photoshop" size={13} />
              <Icon name="logos:blender" size={13} />
              <Icon name="logos:notion-icon" size={13} />
            </Frame>
            <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI">Design</Text>
          </Frame>
          <Frame name="Frame" flex="col" h={84} w={126} gap={6} justify="center" items="center" rounded={4}>
            <Frame name="Frame" flex="row" w={42} h={42} gap={3} wrap p={6} bg="#FFFFFFB3" stroke="#0000000F" rounded={6}>
              <Icon name="simple-icons:steam" size={13} color="#1B2838" />
              <Icon name="simple-icons:epicgames" size={13} color="#1A1A1A" />
              <Icon name="simple-icons:modrinth" size={13} color="#1BD96A" />
              <Icon name="logos:discord-icon" size={13} />
            </Frame>
            <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI">Gaming</Text>
          </Frame>
          <Frame name="Frame" flex="col" h={84} w={126} gap={6} justify="center" items="center" rounded={4}>
            <Frame name="Frame" flex="row" w={42} h={42} gap={3} wrap p={6} bg="#FFFFFFB3" stroke="#0000000F" rounded={6}>
              <Icon name="simple-icons:claude" size={13} color="#D97757" />
              <Icon name="logos:openai-icon" size={13} />
              <Icon name="simple-icons:googlegemini" size={13} color="#8E75FF" />
              <Icon name="logos:jetbrains-icon" size={13} />
            </Frame>
            <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI">AI Agents</Text>
          </Frame>
        </Frame>
        <Frame name="Frame" flex="row" gap={4}>
          <Frame name="Frame" flex="col" h={84} w={126} gap={6} justify="center" items="center" rounded={4}>
            <Icon name="logos:chrome" size={32} />
            <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI">Chrome</Text>
          </Frame>
          <Frame name="Frame" flex="col" h={84} w={126} gap={6} justify="center" items="center" rounded={4}>
            <Icon name="logos:spotify-icon" size={32} />
            <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI">Spotify</Text>
          </Frame>
          <Frame name="Frame" flex="col" h={84} w={126} gap={6} justify="center" items="center" rounded={4}>
            <Icon name="logos:obsidian-icon" size={32} />
            <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI">Obsidian</Text>
          </Frame>
          <Frame name="Frame" flex="col" h={84} w={126} gap={6} justify="center" items="center" rounded={4}>
            <Icon name="vscode-icons:file-type-powershell" size={32} />
            <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI">dev-up.ps1</Text>
          </Frame>
        </Frame>
      </Frame>
      <Frame name="Frame" flex="row" w="fill" items="center" py={0} px={4}>
        <Frame name="Frame" flex="row" grow={1} gap={6} items="center">
          <Icon name="fluent:chevron-right-16-regular" size={12} color="#5F5F5F" />
          <Text name="Text" color="#1A1A1A" font="Segoe UI" weight={600}>Recent</Text>
          <Text name="Text" color="#8A8A8A" size={12} font="Segoe UI">· 3 items</Text>
        </Frame>
      </Frame>
      <Frame name="Frame" w="fill" h={53} grow={1} />
      <Frame name="Frame" w="fill" h={1} bg="#0000000F" />
      <Frame name="Frame" flex="row" w="fill" items="center">
        <Frame name="Frame" flex="row" grow={1} gap={6} items="center">
          <Frame name="Frame" flex="row" h={30} gap={6} items="center" py={0} px={8} rounded={4}>
            <Icon name="fluent:edit-20-regular" size={14} color="#1A1A1A" />
            <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI">Edit sections</Text>
          </Frame>
        </Frame>
        <Frame name="Frame" flex="row" w={30} h={30} justify="center" items="center" rounded={4}>
          <Icon name="fluent:settings-20-regular" size={16} color="#1A1A1A" />
        </Frame>
      </Frame>
    </Frame>
    <Frame name="Frame" w={1} h="fill" bg="#0000000F" />
    <Frame name="Frame" flex="col" w={279} h="fill" gap={10} p={18} bg="#EBEBEB80">
      <Frame name="Frame" flex="row" w="fill" gap={10} items="center">
        <Text name="Text" grow={1} color="#1A1A1A" font="Segoe UI" weight={600}>Widgets</Text>
        <Icon name="fluent:add-16-regular" size={16} color="#1A1A1A" />
        <Icon name="fluent:chevron-right-16-regular" size={14} color="#5F5F5F" />
      </Frame>
      <Frame name="Frame" flex="col" w="fill" gap={8} p={12} bg="#FFFFFF" stroke="#0000000F" rounded={8}>
        <Frame name="Frame" flex="row" w="fill" gap={8} items="center">
          <Icon name="simple-icons:claude" size={16} color="#D97757" />
          <Text name="Text" grow={1} color="#1A1A1A" size={12} font="Segoe UI" weight={600}>Claude · weekly usage</Text>
          <Text name="Text" color="#5F5F5F" size={12} font="Segoe UI">62%</Text>
        </Frame>
        <Frame name="Frame" flex="row" h={4} w="fill" bg="#0000000F" rounded={2}>
          <Frame name="Frame" w={150} h={4} bg="#0067C0" rounded={2} />
        </Frame>
        <Text name="Text" color="#8A8A8A" size={11} font="Segoe UI">Resets in 3 days</Text>
      </Frame>
      <Frame name="Frame" flex="col" w="fill" gap={8} p={12} bg="#FFFFFF" stroke="#0000000F" rounded={8}>
        <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI" weight={600}>Subscriptions</Text>
        <Frame name="Frame" flex="row" w="fill" gap={8} items="center">
          <Icon name="logos:spotify-icon" size={16} />
          <Text name="Text" grow={1} color="#1A1A1A" size={12} font="Segoe UI">Spotify</Text>
          <Text name="Text" color="#5F5F5F" size={11} font="Segoe UI">in 3 days</Text>
        </Frame>
        <Frame name="Frame" flex="row" w="fill" gap={8} items="center">
          <Icon name="simple-icons:openai" size={15} color="#1A1A1A" />
          <Text name="Text" grow={1} color="#1A1A1A" size={12} font="Segoe UI">ChatGPT Plus</Text>
          <Text name="Text" color="#5F5F5F" size={11} font="Segoe UI">in 12 days</Text>
        </Frame>
      </Frame>
      <Frame name="Frame" flex="col" w="fill" gap={6} p={12} bg="#FFFFFF" stroke="#0000000F" rounded={8}>
        <Frame name="Frame" flex="row" w="fill" gap={8} items="center">
          <Frame name="Frame" w={8} h={8} bg="#0F7B0F" rounded={4} />
          <Text name="Text" grow={1} color="#1A1A1A" size={12} font="Segoe UI" weight={600}>Dev set running</Text>
        </Frame>
        <Text name="Text" color="#5F5F5F" size={11} font="Segoe UI">5 of 7 apps open · 2 monitors</Text>
      </Frame>
    </Frame>
  </Frame>
  <Frame name="Taskbar" y={702} flex="row" w={1200} h={48} gap={16} justify="center" items="center" bg="#F3F3F3" stroke="#0000000F">
    <Icon name="logos:microsoft-windows-icon" size={22} />
    <Icon name="fluent-emoji-flat:file-folder" size={24} />
    <Icon name="logos:microsoft-edge" size={22} />
  </Frame>
  <Frame name="Dock" x={366} y={638} w={468} h={65}>
    <Vector name="Vector" w={468} h={65} bg="#F3F3F3" shadow="0 -4 18 #0000001A" paths={[
      {
        windingRule: "NONZERO",
        data: "M0 65C13.254833995939043 65 24 54.25483399593904 24 41L24 12C24 5.372583002030481 29.372583002030478 1.7763568394002505e-15 36 0L432 0C438.62741699796953 0 444 5.3725830020304794 444 12L444 41C444 54.254833995939045 454.74516600406093 65 468 65L0 65Z"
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
  <Frame name="Scrim" x={170} y={186} w={860} h={440} bg="#F3F3F399" rounded={8} />
  <Frame name="Set popup" x={220} y={218} flex="col" w={480} gap={14} items="center" p={24} bg="#F9F9F9" stroke="#0000001A" rounded={8} shadow="0 16 48 #00000040">
    <Frame name="Frame" flex="col" gap={2} items="center">
      <Frame name="Frame" flex="row" gap={8} items="center">
        <Text name="Text" color="#1A1A1A" size={20} font="Segoe UI" weight={600}>Dev</Text>
        <Icon name="fluent:edit-20-regular" size={14} color="#8A8A8A" />
      </Frame>
      <Text name="Text" color="#5F5F5F" size={12} font="Segoe UI">7 items · layout saved for 2 monitors</Text>
    </Frame>
    <Frame name="Frame" flex="col" gap={4}>
      <Frame name="Frame" flex="row" gap={4}>
        <Frame name="Frame" flex="col" h={80} w={100} gap={6} justify="center" items="center" bg="#FFFFFF" stroke="#1A1A1A" rounded={4}>
          <Icon name="logos:visual-studio-code" size={30} />
          <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI">VS Code</Text>
        </Frame>
        <Frame name="Frame" flex="col" h={80} w={100} gap={6} justify="center" items="center" rounded={4}>
          <Icon name="logos:chrome" size={30} />
          <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI">Chrome</Text>
        </Frame>
        <Frame name="Frame" flex="col" h={80} w={100} gap={6} justify="center" items="center" rounded={4}>
          <Icon name="simple-icons:github" size={28} color="#1A1A1A" />
          <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI">GitHub Desktop</Text>
        </Frame>
        <Frame name="Frame" flex="col" h={80} w={100} gap={6} justify="center" items="center" rounded={4}>
          <Icon name="logos:docker-icon" size={30} />
          <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI">Docker</Text>
        </Frame>
      </Frame>
      <Frame name="Frame" flex="row" gap={4}>
        <Frame name="Frame" flex="col" h={80} w={100} gap={6} justify="center" items="center" rounded={4}>
          <Icon name="logos:postman-icon" size={30} />
          <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI">Postman</Text>
        </Frame>
        <Frame name="Frame" flex="col" h={80} w={100} gap={6} justify="center" items="center" rounded={4}>
          <Icon name="logos:notion-icon" size={28} />
          <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI">Notion</Text>
        </Frame>
        <Frame name="Frame" flex="col" h={80} w={100} gap={6} justify="center" items="center" rounded={4}>
          <Icon name="vscode-icons:file-type-powershell" size={30} />
          <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI">dev-up.ps1</Text>
        </Frame>
        <Frame name="Frame" flex="col" h={80} w={100} gap={6} justify="center" items="center" rounded={4}>
          <Frame name="Frame" flex="row" w={30} h={30} justify="center" items="center" stroke="#0000001A" rounded={4}>
            <Icon name="fluent:add-16-regular" size={14} color="#5F5F5F" />
          </Frame>
          <Text name="Text" color="#5F5F5F" size={12} font="Segoe UI">Add</Text>
        </Frame>
      </Frame>
    </Frame>
    <Frame name="Frame" flex="row" gap={8} items="center">
      <Frame name="Frame" flex="row" h={32} gap={6} items="center" py={0} px={14} bg="#0067C0" rounded={4}>
        <Icon name="fluent:play-20-regular" size={14} color="#FFFFFF" />
        <Text name="Text" color="#FFFFFF" size={13} font="Segoe UI" weight={600}>Launch set</Text>
      </Frame>
      <Frame name="Frame" flex="row" h={32} gap={6} items="center" py={0} px={14} bg="#FFFFFF" stroke="#0000001A" rounded={4}>
        <Icon name="fluent:window-multiple-20-regular" size={14} color="#1A1A1A" />
        <Text name="Text" color="#1A1A1A" size={13} font="Segoe UI">Edit layout</Text>
      </Frame>
      <Frame name="Frame" flex="row" w={32} h={32} justify="center" items="center" bg="#FFFFFF" stroke="#0000001A" rounded={4}>
        <Icon name="fluent:more-horizontal-20-regular" size={14} color="#1A1A1A" />
      </Frame>
    </Frame>
  </Frame>
</Frame>