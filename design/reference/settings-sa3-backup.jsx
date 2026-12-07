<Frame name="SA3 · In-window · Backup" y={830} w={1200} h={750} bg="#D9E4F5" overflow="hidden">
  <Ellipse name="Ellipse" x={240} y={160} w={720} h={560} bg="#7FB0EE" effects={[foregroundBlur(150)]} />
  <Frame name="Frame" x={20} y={20} flex="col" w={320} gap={4} p={14} bg="#FFFFFFE6" stroke="#0000000F" rounded={8}>
    <Text name="Text" color="#1A1A1A" size={15} font="Segoe UI" weight={600} fontFeatures={{ liga: true, calt: true }}>SA3 · In-window · Backup</Text>
    <Text name="Text" w="fill" color="#5F5F5F" size={12} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Export/import of sets, pins, docks and preferences. Paths are made portable so the file works on another PC.</Text>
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
    <Frame name="Nav" flex="col" h="fill" w={196} gap={2} pt={18} pr={10} pb={14} pl={10}>
      <Frame name="Frame" flex="row" h={32} gap={10} items="center" py={0} px={8}>
        <Icon name="fluent:arrow-left-20-regular" size={16} color="#1A1A1A" />
        <Text name="Text" color="#1A1A1A" font="Segoe UI" weight={600} fontFeatures={{ liga: true, calt: true }}>Settings</Text>
      </Frame>
      <Frame name="Frame" w={1} h={10} />
      <Frame name="Frame" flex="row" w="fill" h={34} gap={10} items="center" pr={10} rounded={4}>
        <Frame name="Frame" w={3} h={16} bg="#0067C000" rounded={2} />
        <Icon name="fluent:settings-20-regular" size={16} color="#1A1A1A" />
        <Text name="Text" color="#1A1A1A" size={13} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>General</Text>
      </Frame>
      <Frame name="Frame" flex="row" w="fill" h={34} gap={10} items="center" pr={10} rounded={4}>
        <Frame name="Frame" w={3} h={16} bg="#0067C000" rounded={2} />
        <Icon name="fluent:panel-top-expand-20-regular" size={16} color="#1A1A1A" />
        <Text name="Text" color="#1A1A1A" size={13} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Dock</Text>
      </Frame>
      <Frame name="Frame" flex="row" w="fill" h={34} gap={10} items="center" pr={10} rounded={4}>
        <Frame name="Frame" w={3} h={16} bg="#0067C000" rounded={2} />
        <Icon name="fluent:apps-20-regular" size={16} color="#1A1A1A" />
        <Text name="Text" color="#1A1A1A" size={13} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Apps</Text>
      </Frame>
      <Frame name="Frame" flex="row" w="fill" h={34} gap={10} items="center" pr={10} bg="#FFFFFFB3" rounded={4}>
        <Frame name="Frame" w={3} h={16} bg="#0067C0" rounded={2} />
        <Icon name="fluent:archive-20-regular" size={16} color="#1A1A1A" />
        <Text name="Text" color="#1A1A1A" size={13} font="Segoe UI" weight={600} fontFeatures={{ liga: true, calt: true }}>Backup</Text>
      </Frame>
      <Frame name="Frame" flex="row" w="fill" h={34} gap={10} items="center" pr={10} rounded={4}>
        <Frame name="Frame" w={3} h={16} bg="#0067C000" rounded={2} />
        <Icon name="fluent:info-20-regular" size={16} color="#1A1A1A" />
        <Text name="Text" color="#1A1A1A" size={13} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>About</Text>
      </Frame>
      <Frame name="Frame" w="fill" h={165} grow={1} />
      <Frame name="Frame" flex="col" py={0} px={8}>
        <Text name="Text" color="#8A8A8A" size={11} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Zuno 0.1.0</Text>
      </Frame>
    </Frame>
    <Frame name="Content" flex="col" h="fill" w={664} grow={1} gap={4} pt={18} pr={24} pb={16} pl={8} overflow="hidden">
      <Text name="Text" color="#1A1A1A" size={20} font="Segoe UI" weight={600} fontFeatures={{ liga: true, calt: true }}>Backup</Text>
      <Frame name="Frame" w={1} h={8} />
      <Frame name="Frame" flex="row" w="fill" h={60} gap={14} items="center" py={0} px={16} bg="#FFFFFFB3" stroke="#0000000F" rounded={4}>
        <Icon name="fluent:arrow-export-20-regular" size={18} color="#1A1A1A" />
        <Frame name="Frame" flex="col" w={483} grow={1} gap={1}>
          <Text name="Text" color="#1A1A1A" size={13} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Export settings</Text>
          <Text name="Text" color="#5F5F5F" size={11} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Sets, pinned items, docks and preferences in one file</Text>
        </Frame>
        <Frame name="Frame" flex="row" h={32} items="center" py={0} px={14} bg="#FFFFFF" stroke="#0000001A" rounded={4}>
          <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Export…</Text>
        </Frame>
      </Frame>
      <Frame name="Frame" flex="row" w="fill" h={60} gap={14} items="center" py={0} px={16} bg="#FFFFFFB3" stroke="#0000000F" rounded={4}>
        <Icon name="fluent:arrow-import-20-regular" size={18} color="#1A1A1A" />
        <Frame name="Frame" flex="col" w={481} grow={1} gap={1}>
          <Text name="Text" color="#1A1A1A" size={13} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Import settings</Text>
          <Text name="Text" color="#5F5F5F" size={11} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Replaces the current setup; app paths adapt to this PC</Text>
        </Frame>
        <Frame name="Frame" flex="row" h={32} items="center" py={0} px={14} bg="#FFFFFF" stroke="#0000001A" rounded={4}>
          <Text name="Text" color="#1A1A1A" size={12} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Import…</Text>
        </Frame>
      </Frame>
      <Frame name="Frame" flex="row" w="fill" h={60} gap={14} items="center" py={0} px={16} bg="#FFFFFFB3" stroke="#0000000F" rounded={4}>
        <Icon name="fluent:arrow-reset-20-regular" size={18} color="#1A1A1A" />
        <Frame name="Frame" flex="col" w={488} grow={1} gap={1}>
          <Text name="Text" color="#1A1A1A" size={13} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Reset to defaults</Text>
          <Text name="Text" color="#5F5F5F" size={11} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Asks for confirmation; export first to keep a copy</Text>
        </Frame>
        <Frame name="Frame" flex="row" h={32} items="center" py={0} px={14} bg="#FFFFFF" stroke="#0000001A" rounded={4}>
          <Text name="Text" color="#C42B1C" size={12} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Reset…</Text>
        </Frame>
      </Frame>
      <Frame name="Frame" w={1} h={6} />
      <Frame name="Frame" flex="row" w="fill" gap={10} items="center" py={10} px={14} bg="#FFFFFF80" stroke="#0000000F" rounded={4}>
        <Icon name="fluent:info-20-regular" size={16} color="#0067C0" />
        <Text name="Text" grow={1} color="#5F5F5F" size={11} font="Segoe UI" fontFeatures={{ liga: true, calt: true }}>Last export: Dec 6, 2026 · zuno-settings.json · Recent apps are not included.</Text>
      </Frame>
    </Frame>
  </Frame>
</Frame>