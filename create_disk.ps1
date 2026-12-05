$vdm = "C:\Program Files\VMware\VMware Workstation\vmware-vdiskmanager.exe"
$vmdk = "H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-uefi-test\marklinux-uefi-test.vmdk"

Write-Host "Creating virtual disk..."
& $vdm -c -s 20GB -a lsilogic -t 0 $vmdk
Write-Host "Virtual disk creation completed"
